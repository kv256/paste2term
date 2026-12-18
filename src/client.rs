use crate::config::{Config, safe_relative};
use crate::{MAX_BYTES, dimensions_ok, read_bounded, validated_extension};
use anyhow::{Context, Result, bail, ensure};
use image::{ImageEncoder, codecs::png::PngEncoder};
#[cfg(any(windows, test))]
use std::path::PathBuf;
use std::{
    fs::{self, File},
    io::{Read, Seek},
    path::Path,
    process::Command,
    time::Duration,
};
use wait_timeout::ChildExt;

#[derive(Debug, Eq, PartialEq)]
pub struct Payload {
    bytes: Vec<u8>,
    extension: String,
}

fn safe_extension(ext: &str) -> bool {
    (1..=16).contains(&ext.len()) && ext.bytes().all(|c| c.is_ascii_alphanumeric())
}

fn prefix(ext: &str) -> &'static str {
    if ext == "png" { "tp-" } else { "tp-file-" }
}

fn is_cache_file(name: &str, ext: &str) -> bool {
    name.strip_prefix(prefix(ext))
        .and_then(|s| s.strip_suffix(ext))
        .and_then(|s| s.strip_suffix('.'))
        .is_some_and(|s| s.len() == 16 && s.bytes().all(|c| c.is_ascii_alphanumeric()))
}

// SSH passes the command through the login shell. Let sh interpret the script
// and pass each validated path component as a separate positional argument.
// Use POSIX sh and portable utilities so both Linux and macOS hosts work.
const RESERVE: &str = r#"sh -ec '
export LC_ALL=C
umask 077
prefix=$1
ext=$2
shift 2
cd "${HOME:?}"
for part in "$@"; do
    if [ -L "$part" ]; then
        echo "Refusing cache directory symlink: $part" >&2
        exit 1
    fi
    mkdir -p "$part"
    cd "./$part"
done
reserved=""
tries=0
while [ "$tries" -lt 16 ]; do
    tries=$((tries + 1))
    raw=$(dd if=/dev/urandom bs=256 count=1 2>/dev/null | tr -dc "A-Za-z0-9" || :)
    id=${raw%"${raw#????????????????}"}
    if [ "${#id}" -ne 16 ]; then
        continue
    fi
    candidate="$PWD/${prefix}${id}.${ext}"
    if [ ! -e "$candidate" ] && [ ! -L "$candidate" ] && (set -C; : > "$candidate") 2>/dev/null; then
        reserved=$candidate
        break
    fi
done
if [ -z "$reserved" ]; then
    echo "Failed to reserve a private cache file." >&2
    exit 1
fi
printf "%s\n" "$reserved"
set --
for f in ./tp-????????????????.png ./tp-file-????????????????.*; do
    if [ -L "$f" ] || [ ! -f "$f" ]; then
        continue
    fi
    base=${f#./}
    case $base in
        tp-[A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9].png)
            set -- "$@" "$f"
            ;;
        tp-file-[A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9][A-Za-z0-9].*)
            fext=${base#tp-file-????????????????.}
            case $fext in
                ""|*[!A-Za-z0-9]*|?????????????????*) ;;
                *) set -- "$@" "$f" ;;
            esac
            ;;
    esac
    if [ "$#" -ge 200 ]; then
        find "$@" -prune -type f -mmin +10080 -exec rm -f -- {} + 2>/dev/null || :
        set --
    fi
done
if [ "$#" -gt 0 ]; then
    find "$@" -prune -type f -mmin +10080 -exec rm -f -- {} + 2>/dev/null || :
fi
' sh"#;

impl Config {
    fn reserve_command(&self, ext: &str) -> Result<String> {
        ensure!(safe_extension(ext), "无效文件扩展名");
        Ok(format!(
            "{RESERVE} {} {ext} {}",
            prefix(ext),
            self.cache_dir.replace('/', " ")
        ))
    }

    fn response(&self, reply: &str, ext: &str) -> Result<String> {
        let path = reply.strip_suffix('\n').unwrap_or(reply);
        let path = path.strip_suffix('\r').unwrap_or(path);
        let rel = path.strip_prefix('/').context("服务器没有返回绝对路径")?;
        let (parent, file) = rel.rsplit_once('/').context("缺少缓存目录")?;
        ensure!(
            safe_relative(rel)
                && Path::new(parent).ends_with(&self.cache_dir)
                && is_cache_file(file, ext),
            "服务器返回的文件路径不符合预期"
        );
        Ok(path.into())
    }

    pub fn upload(&self, index: usize, payload: &Payload, check: bool) -> Result<String> {
        let ext = &payload.extension;
        let host = &self.hosts[index].host;
        // Avoid streaming binary data through stdin on Windows OpenSSH.
        let mut reserve = openssh("ssh")?;
        reserve.args(["-n", "-T", host, &self.reserve_command(ext)?]);
        let path = self.response(&execute(reserve)?, ext)?;
        let temp = tempfile::tempdir()?;
        fs::write(temp.path().join("payload"), &payload.bytes)?;
        // Only the validated absolute remote path enters the batch file.
        let mut batch = format!("put payload {path}\n");
        if check {
            batch.push_str(&format!("rm {path}\n"));
        }
        fs::write(temp.path().join("upload.batch"), batch)?;
        let mut sftp = openssh("sftp")?;
        sftp.current_dir(temp.path())
            .args(["-q", "-b", "upload.batch", host]);
        execute(sftp)?;
        Ok(path)
    }
}

fn openssh(name: &str) -> Result<Command> {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let sys = std::env::var_os("SystemRoot").context("SystemRoot missing")?;
        let mut cmd = Command::new(
            PathBuf::from(sys)
                .join(r"System32\OpenSSH")
                .join(format!("{name}.exe")),
        );
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new(name);
    cmd.args([
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "ConnectTimeout=5",
        "-o",
        "ServerAliveInterval=5",
        "-o",
        "ServerAliveCountMax=2",
    ]);
    Ok(cmd)
}

fn execute(mut cmd: Command) -> Result<String> {
    let mut out = tempfile::tempfile()?;
    let mut err = tempfile::tempfile()?;
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(err.try_clone()?)
        .spawn()
        .context("启动 OpenSSH 失败")?;
    let Some(status) = child.wait_timeout(Duration::from_secs(30))? else {
        let _ = child.kill();
        let _ = child.wait();
        bail!("SSH 上传超时");
    };
    if !status.success() {
        err.rewind()?;
        let mut buf = Vec::new();
        err.take(2048).read_to_end(&mut buf)?;
        bail!(
            "SSH 上传失败 ({status}) {}",
            String::from_utf8_lossy(&buf).trim()
        );
    }
    out.rewind()?;
    let mut reply = String::new();
    out.take(4097).read_to_string(&mut reply)?;
    ensure!(reply.len() <= 4096, "服务器响应过长");
    Ok(reply)
}

pub fn encode(image: &image::RgbaImage) -> Result<Payload> {
    dimensions_ok(image.width(), image.height())?;
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes).write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    ensure!(bytes.len() as u64 <= MAX_BYTES, "PNG 超过 32 MiB");
    Ok(Payload {
        bytes,
        extension: "png".into(),
    })
}

pub fn from_file(path: &Path) -> Result<Payload> {
    ensure!(path.is_file(), "请选择单个普通文件");
    let file = File::open(path)?;
    ensure!(file.metadata()?.len() <= MAX_BYTES, "文件不能超过 32 MiB");
    let bytes = read_bounded(file)?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .filter(|s| safe_extension(s))
        .unwrap_or("bin");
    let extension = validated_extension(&bytes, ext)?.to_owned();
    Ok(Payload { bytes, extension })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageFormat;

    const EXAMPLE: &str = include_str!("../paste2term.example.toml");
    #[test]
    fn config_rejects_fragments_that_change_commands() {
        assert!(Config::parse(EXAMPLE).is_ok());
        assert!(Config::parse(&format!("{EXAMPLE}\nreceiver = 'obsolete'")).is_err());
        for (k, v) in [
            ("user@example.org", "-foo"),
            ("user@example.org", "a b"),
            (".cache/paste2term", ".cache/test;exit"),
            (".cache/paste2term", ".cache/test dir"),
            (".cache/paste2term", ".cache/-test"),
            (".cache/paste2term", ".cache/../bin"),
            (".cache/paste2term", "/tmp/cache"),
        ] {
            assert!(Config::parse(&EXAMPLE.replace(k, v)).is_err(), "{v}");
        }
    }
    #[test]
    fn only_accept_single_cache_path() {
        let cfg = Config::parse(EXAMPLE).unwrap();
        let ok = "/home/user/.cache/paste2term/tp-1234AbCd5678EfGh.png";
        assert_eq!(cfg.response(&format!("{ok}\r\n"), "png").unwrap(), ok);
        let doc = "/home/user/.cache/paste2term/tp-file-1234AbCd5678EfGh.pdf";
        assert_eq!(cfg.response(doc, "pdf").unwrap(), doc);
        assert!(cfg.response(doc, "zip").is_err());
        assert!(
            cfg.response(&doc.replace("tp-file-", "tp-"), "pdf")
                .is_err()
        );
        for bad in [
            "",
            "a b",
            "x;exit",
            "foo.bar",
            "a/b",
            "a\nb",
            "0123456789abcdef0",
        ] {
            assert!(cfg.reserve_command(bad).is_err());
        }
        for bad in [
            format!("{ok}\nwhoami"),
            format!("{ok}\n\n"),
            format!("{ok};echo"),
            ok.replace(".cache", "temp"),
            ok.replace("user", "../user"),
            ok.replace("user", "!foo"),
            ok.replace("1234", "_"),
        ] {
            assert!(cfg.response(&bad, "png").is_err(), "{bad}");
        }
    }

    #[cfg(target_os = "linux")]
    mod remote {
        use super::*;
        use std::os::unix::fs::{PermissionsExt, symlink};

        fn reserve_with(shell: &str, cfg: &Config, home: &Path, ext: &str) -> Result<PathBuf> {
            let output = Command::new(shell)
                .env("HOME", home)
                .args(["-c", &cfg.reserve_command(ext)?])
                .output()?;
            ensure!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            Ok(cfg
                .response(&String::from_utf8(output.stdout)?, ext)?
                .into())
        }

        fn reserve(cfg: &Config, home: &Path, ext: &str) -> Result<PathBuf> {
            reserve_with("sh", cfg, home, ext)
        }

        #[test]
        fn reservations_are_private_and_unique() {
            let home = tempfile::tempdir().unwrap();
            let cfg = Config::parse(&EXAMPLE.replace(".cache/", ".cache/nested/")).unwrap();
            let a = reserve(&cfg, home.path(), "png").unwrap();
            let b = reserve(&cfg, home.path(), "png").unwrap();
            assert_ne!(a, b);
            let dir = home.path().join(&cfg.cache_dir);
            assert_eq!(a.parent(), Some(dir.as_path()));
            assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, 0o700);
            assert_eq!(a.metadata().unwrap().permissions().mode() & 0o777, 0o600);
            // Also verify login shells like bash and zsh (default on macOS) when installed.
            for shell in ["bash", "zsh"] {
                if Command::new(shell).arg("--version").output().is_ok() {
                    let c = reserve_with(shell, &cfg, home.path(), "pdf").unwrap();
                    assert_eq!(c.metadata().unwrap().permissions().mode() & 0o777, 0o600);
                }
            }
        }

        #[test]
        fn only_old_own_files_expire() {
            let home = tempfile::tempdir().unwrap();
            let cfg = Config::parse(EXAMPLE).unwrap();
            let old = reserve(&cfg, home.path(), "png").unwrap();
            let old_doc = reserve(&cfg, home.path(), "DOCX").unwrap();
            let unrelated = old.with_file_name("tp-1234567890abcdef.pdf");
            let fresh = reserve(&cfg, home.path(), "pdf").unwrap();
            let other = old.with_file_name("tp-1234_67890123456.png");
            let multi_dot = old.with_file_name("tp-file-1234567890abcdef.tar.gz");
            let long_ext = old.with_file_name("tp-file-1234567890abcdef.12345678901234567");
            let matching_dir = old.with_file_name("tp-abcdef1234567890.png");
            fs::create_dir(&matching_dir).unwrap();
            let nested = old.with_file_name("nested");
            fs::create_dir(&nested).unwrap();
            let child = nested.join(old.file_name().unwrap());
            let link = old.with_file_name("tp-0123456789abcdef.png");
            symlink(&other, &link).unwrap();
            let expired = std::time::SystemTime::now() - Duration::from_secs(8 * 86400);
            for p in [
                &old, &old_doc, &unrelated, &other, &multi_dot, &long_ext, &child,
            ] {
                File::create(p).unwrap().set_modified(expired).unwrap();
            }
            fs::File::open(&matching_dir)
                .unwrap()
                .set_modified(expired)
                .unwrap();
            reserve(&cfg, home.path(), "png").unwrap();
            assert!(!old.exists() && !old_doc.exists());
            assert!(unrelated.exists());
            assert!(
                fresh.exists()
                    && other.exists()
                    && multi_dot.exists()
                    && long_ext.exists()
                    && matching_dir.is_dir()
                    && child.exists()
                    && link.is_symlink()
            );
        }

        #[test]
        fn refuses_symlinks_in_cache_path() {
            let home = tempfile::tempdir().unwrap();
            let outside = tempfile::tempdir().unwrap();
            let cfg = Config::parse(EXAMPLE).unwrap();
            symlink(outside.path(), home.path().join(".cache")).unwrap();
            assert!(reserve(&cfg, home.path(), "png").is_err());
            assert_eq!(outside.path().read_dir().unwrap().count(), 0);
        }
    }

    #[test]
    fn image_files_keep_their_bytes_and_bitmaps_become_png() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("测试 image");
        let img = image::RgbImage::new(7, 5);
        for (format, ext) in [
            (ImageFormat::Png, "png"),
            (ImageFormat::Gif, "gif"),
            (ImageFormat::Jpeg, "jpg"),
            (ImageFormat::Bmp, "bmp"),
            (ImageFormat::WebP, "webp"),
        ] {
            img.save_with_format(&path, format).unwrap();
            let payload = from_file(&path).unwrap();
            assert_eq!(payload.bytes, fs::read(&path).unwrap());
            assert_eq!(payload.extension, ext);
        }
        let png = encode(&image::RgbaImage::new(8, 6)).unwrap();
        assert_eq!(png.extension, "png");
        assert_eq!(image::guess_format(&png.bytes).unwrap(), ImageFormat::Png);
        let jpg = path.with_extension("jpeg");
        img.save(&jpg).unwrap();
        assert_eq!(from_file(&jpg).unwrap().extension, "jpeg");
        fs::write(&jpg, b"broken image").unwrap();
        assert!(from_file(&jpg).is_err());
        assert!(dimensions_ok(3840, 2160).is_ok());
        assert!(dimensions_ok(9000, 9000).is_err());
    }

    #[test]
    fn regular_files_keep_bytes_and_only_safe_extensions() {
        let dir = tempfile::tempdir().unwrap();
        for (name, ext) in [
            ("测试 report.pdf", "pdf"),
            ("package.tar.gz", "gz"),
            ("report.DOCX", "DOCX"),
            ("no-extension", "bin"),
            ("file.文档", "bin"),
            ("file.a;exit", "bin"),
            ("file.12345678901234567", "bin"),
        ] {
            let path = dir.path().join(name);
            let bytes = b"BM test\0\xff";
            fs::write(&path, bytes).unwrap();
            let payload = from_file(&path).unwrap();
            assert_eq!(payload.bytes, bytes);
            assert_eq!(payload.extension, ext);
        }
        assert!(from_file(dir.path()).is_err());
        let path = dir.path().join("test.zip");
        File::create(&path).unwrap();
        assert!(from_file(&path).unwrap().bytes.is_empty());
        File::create(&path).unwrap().set_len(MAX_BYTES + 1).unwrap();
        assert!(from_file(&path).is_err());
    }
}
