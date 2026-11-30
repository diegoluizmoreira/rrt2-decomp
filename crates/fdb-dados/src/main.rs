//! `fdb-validar`: valida o catálogo de dados históricos e as referências `D-NNN` do conteúdo.
//!
//! Uso: `fdb-validar <catalogo.md> [arquivos ou pastas de conteúdo...]`
//! Sai com código 1 se houver qualquer problema.

use std::path::{Path, PathBuf};

use anyhow::Context;
use clap::Parser;

#[derive(Parser)]
#[command(about = "Valida o catálogo de dados do Ferrovias do Brasil e as referências D-NNN")]
struct Args {
    /// O catálogo (docs/dados/catalogo.md)
    catalogo: PathBuf,
    /// Arquivos ou pastas de conteúdo cujas referências D-NNN devem existir (.md, .toml, .txt)
    conteudo: Vec<PathBuf>,
}

fn arquivos(p: &Path, out: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    if p.is_dir() {
        let mut filhos: Vec<_> = std::fs::read_dir(p)?.collect::<Result<_, _>>()?;
        filhos.sort_by_key(|e| e.path());
        for e in filhos {
            arquivos(&e.path(), out)?;
        }
    } else if p
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "md" | "toml" | "txt"))
    {
        out.push(p.to_path_buf());
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let a = Args::parse();
    let texto = std::fs::read_to_string(&a.catalogo)
        .with_context(|| format!("lendo {}", a.catalogo.display()))?;
    let (cat, probs) = fdb_dados::ler_catalogo(&texto);
    let mut total = 0;
    for p in &probs {
        println!("{}: {p}", a.catalogo.display());
        total += 1;
    }
    let mut lista = Vec::new();
    for c in &a.conteudo {
        arquivos(c, &mut lista)?;
    }
    for f in &lista {
        if f == &a.catalogo {
            continue;
        }
        let t = std::fs::read_to_string(f).with_context(|| format!("lendo {}", f.display()))?;
        for p in fdb_dados::referencias_quebradas(&cat, &t) {
            println!("{}: {p}", f.display());
            total += 1;
        }
    }
    let (mut fatos, mut est, mut bal) = (0, 0, 0);
    for r in &cat.registros {
        match r.tipo {
            fdb_dados::Tipo::Fato => fatos += 1,
            fdb_dados::Tipo::Estimativa => est += 1,
            fdb_dados::Tipo::Balanceamento => bal += 1,
        }
    }
    println!(
        "{} registros ({fatos} fato, {est} estimativa, {bal} balanceamento); {} arquivo(s) de conteúdo; {total} problema(s)",
        cat.registros.len(),
        lista.len()
    );
    if total > 0 {
        std::process::exit(1);
    }
    Ok(())
}
