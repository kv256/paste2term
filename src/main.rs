#![cfg_attr(windows, windows_subsystem = "windows")]

mod client;
mod config;
#[cfg(windows)]
mod desktop;
mod shortcut;
#[cfg(windows)]
mod startup;
#[cfg(windows)]
mod tray;
mod ui;

use config::{Config, Route};

use anyhow::{Context, Result, bail, ensure};
use image::{ImageFormat, ImageReader};
use std::{
    io::{Cursor, Read},
    path::Path,
};

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_PIXELS: u64 = 40_000_000;

fn read_bounded(source: impl Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    source.take(MAX_BYTES + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= MAX_BYTES, "文件不能超过 32 MiB");
    Ok(data)
}

fn dimensions_ok(w: u32, h: u32) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= MAX_PIXELS,
        "图片尺寸无效或超过 4000 万像素"
    );
    Ok(())
}

fn supported_image(format: &ImageFormat) -> bool {
    matches!(
        format,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::Gif
            | ImageFormat::Bmp
            | ImageFormat::WebP
    )
}

fn validated_extension<'a>(data: &[u8], ext: &'a str) -> Result<&'a str> {
    let declared = ImageFormat::from_extension(ext).filter(supported_image);
    let detected = image::guess_format(data).ok().filter(supported_image);
    let Some(format) = detected.or(declared) else {
        return Ok(ext);
    };
    let dimensions = ImageReader::with_format(Cursor::new(data), format).into_dimensions();
    // Plain text can also start with the two-byte BMP signature.
    if format == ImageFormat::Bmp && declared.is_none() && dimensions.is_err() {
        return Ok(ext);
    }
    let (w, h) = dimensions?;
    dimensions_ok(w, h)?;
    image::load_from_memory_with_format(data, format)?;
    Ok(if declared == Some(format) {
        ext
    } else {
        format.extensions_str()[0]
    })
}

fn command_host(cfg: &Config, args: &[String], action: &'static str) -> Result<usize> {
    if let Some(host) = args.first() {
        return cfg.explicit(host);
    }
    match cfg.route("") {
        Route::Direct(i) => Ok(i),
        Route::Ask(detected) => ui::choose(cfg, detected, action)?.context("Canceled."),
    }
}

fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd] if cmd == "config" => ui::settings()?,
        [cmd, rest @ ..] if cmd == "check" && rest.len() <= 1 => {
            let config = Config::load()?;
            let i = command_host(&config, rest, "Check")?;
            let sample = client::encode(&image::RgbaImage::new(4, 4))?;
            let path = config.upload(i, &sample, true)?;
            println!("OK {path} (test image removed)");
        }
        [cmd, file, rest @ ..] if cmd == "upload" && rest.len() <= 1 => {
            let config = Config::load()?;
            let i = command_host(&config, rest, "Upload")?;
            let payload = client::from_file(Path::new(file))?;
            println!("{}", config.upload(i, &payload, false)?);
        }
        [cmd] if cmd == "--version" => println!("paste2term {}", env!("CARGO_PKG_VERSION")),
        [cmd] if cmd == "-h" || cmd == "--help" => {
            println!("paste2term [tray | paste | config | check [HOST] | upload FILE [HOST]]")
        }
        _ if args.is_empty() || args == ["tray"] => {
            #[cfg(windows)]
            tray::run()?;
            #[cfg(not(windows))]
            bail!("The tray is currently available on Windows. Use config, check or upload.");
        }
        [cmd] if cmd == "paste" => {
            #[cfg(windows)]
            desktop::paste(&Config::load()?)?;
            #[cfg(not(windows))]
            bail!("自动粘贴需要 Windows，命令行请使用 check 或 upload FILE");
        }
        _ => bail!("无效参数，请查看 paste2term --help"),
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let Err(err) = run(&args) {
        #[cfg(windows)]
        if args.is_empty() || args == ["tray"] || args == ["paste"] || args == ["config"] {
            desktop::alert(&format!("{err:#}"));
        }
        eprintln!("{err:#}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
