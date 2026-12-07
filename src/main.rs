use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use indicatif::{ProgressBar, ProgressStyle};
use serde::Serialize;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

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
    /// Создать манифест папки
    Manifest {
        /// Путь к папке/файлу
        path: PathBuf,

        /// Путь к файлу для вывода
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Serialize)]
struct FileEntry {
    path: String, // относительный, с '/' (подумай, почему не PathBuf и не '\')
    size: u64,
    hash: String,
}

#[derive(Serialize)]
struct Manifest {
    files: Vec<FileEntry>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Hash { path, expected } => {
            let size = std::fs::metadata(&path)
                .with_context(|| format!("не удалось прочитать {}", path.display()))?
                .len();
            let bar = new_bar(size)?;
            let hash = hash_file(&path, Some(&bar))?;
            bar.finish();
            if let Some(e_hash) = expected
                && !e_hash.eq_ignore_ascii_case(&hash.to_hex())
            {
                bail!("файл повреждён: ожидали {}, получили {}", e_hash, hash)
            }
            println!("Ok: {}", hash);
            Ok(())
        }

        Command::Manifest { path, out } => {
            let manifest = build_manifest(&path)?;
            let output = serde_json::to_string_pretty(&manifest)?;
            if let Some(out) = out {
                std::fs::write(&out, output)
                    .with_context(|| format!("не удалось записать в файл: {}", out.display()))?;
            } else {
                println!("{}", output);
            }
            Ok(())
        }
    }
}

fn to_manifest_path(rel: &Path) -> Result<String> {
    let components = rel.components();
    let mut str_components = Vec::new();
    for component in components {
        match component {
            Component::Normal(name) => {
                str_components.push(
                    name.to_str()
                        .with_context(|| format!("имя файла не в UTF-8: {}", rel.display()))?,
                );
            }
            other => bail!("недопустимая часть пути {:?} в {}", other, rel.display()),
        }
    }
    let path = str_components.join("/");
    Ok(path)
}

fn build_manifest(root: &Path) -> Result<Manifest> {
    let base = if root.is_dir() {
        root
    } else {
        root.parent()
            .with_context(|| format!("у {} нет родительской папки", root.display()))?
    };
     
    let mut files = Vec::new();
    let mut entries = Vec::new();
    let mut total = 0;
    for entry in WalkDir::new(root).sort_by_file_name() {
        let entry = entry?;
        if entry.file_type().is_file() {
            let size = entry.metadata()?.len();
            total += size;
            entries.push((entry, size));
        }
    }

    let bar = new_bar(total)?;

    let count = entries.len();
    for (i, (entry, size)) in entries.into_iter().enumerate() {
        if entry.file_type().is_file() {
            let path = entry.path();
            let rel = path.strip_prefix(base)?;
            bar.set_message(format!("{}/{} {}", i + 1, count, rel.display()));
            let hash = hash_file(path, Some(&bar))?.to_string();
            files.push(FileEntry {
                path: to_manifest_path(rel)?,
                size,
                hash,
            });
        }
    }
    bar.finish();
    Ok(Manifest { files })
}

fn hash_file(path: &Path, bar: Option<&ProgressBar>) -> Result<blake3::Hash> {
    let mut file =
        File::open(path).with_context(|| format!("не удалось открыть {}", path.display()))?;

    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1024 * 1024]; // буфер 1 МБ, переиспользуется

    loop {
        let n = file.read(&mut buf)?; // &mut — даём read право писать в буфер
        if n == 0 {
            break;
        } // 0 байт = конец файла
        hasher.update(&buf[..n]); // срез: только реально прочитанное
        if let Some(bar) = bar {
            bar.inc(n as u64);
        }
    }
    let hash = hasher.finalize();
    Ok(hash)
}

fn new_bar(total: u64) -> Result<ProgressBar> {
    let bar = ProgressBar::new(total);
    bar.set_style(ProgressStyle::with_template(
        "{bar:40} {bytes}/{total_bytes} ({bytes_per_sec})",
    )?);
    Ok(bar)
}
