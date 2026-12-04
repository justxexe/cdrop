use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use indicatif::{ProgressBar, ProgressStyle};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(version, about = "P2P-передача файлов")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Посчитать хэш файла
    Hash {
        /// Путь к файлу
        path: PathBuf,
        /// Ожидаемый хэш для проверки
        #[arg(long)]
        expected: Option<String>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Hash { path, expected } => {
            let hash = hash_file(&path)?;
            if let Some(e_hash) = expected && !e_hash.eq_ignore_ascii_case(&hash.to_hex()) {
                bail!("файл поврежден")
            }
            println!("{}", hash);
            Ok(())
        }
    }
}

fn hash_file(path: &Path) -> Result<blake3::Hash> {
    let mut file =
        File::open(path).with_context(|| format!("не удалось открыть {}", path.display()))?;
    let size = file.metadata()?.len();

    let bar = ProgressBar::new(size);
    bar.set_style(ProgressStyle::with_template(
        "{bar:40} {bytes}/{total_bytes} ({bytes_per_sec})",
    )?);

    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1024 * 1024]; // буфер 1 МБ, переиспользуется

    loop {
        let n = file.read(&mut buf)?; // &mut — даём read право писать в буфер
        if n == 0 {
            break;
        } // 0 байт = конец файла
        hasher.update(&buf[..n]); // срез: только реально прочитанное
        bar.inc(n as u64);
    }
    let hash = hasher.finalize();
    bar.finish();
    Ok(hash)
}
