//! `fdb-inspecionar`: lista, da instalação legítima do jogo, as locomotivas (com anos), as cargas
//! e as tabelas de nomes do LNG — para planejar cenários com as mecânicas existentes.
//! Saída só no terminal: são dados do jogo original e não vão para o repositório.

use anyhow::Context;
use clap::Parser;
use rt2_formats::lng::Lng;
use rt2_sim::data::GameData;
use rt2_sim::exe::Exe;

#[derive(Parser)]
#[command(about = "Lista locomotivas, cargas e tabelas do LNG da instalação do jogo")]
struct Args {
    #[arg(long, env = "RT2_DIR")]
    game_dir: std::path::PathBuf,
    /// Só locomotivas disponíveis neste ano
    #[arg(long)]
    ano: Option<u16>,
}

fn main() -> anyhow::Result<()> {
    let a = Args::parse();
    let exe = Exe::from_bytes(std::fs::read(a.game_dir.join("RT2_PLAT.EXE"))?)?;
    let data = GameData::load(&exe)?;
    let lng = Lng::parse(&std::fs::read(a.game_dir.join("default2.lng")).context("default2.lng")?)?;

    println!("== locomotivas (índice, anos, mph, potência, preço, tipo, nome)");
    for (i, e) in data.engines.iter().enumerate() {
        if a.ano
            .is_some_and(|y| !(e.first_year <= y && y <= e.last_year))
        {
            continue;
        }
        let id = u32::from(data.image.u16(0x0055_34f4 + 2 * i as u32));
        println!(
            "{i:>3} {}–{} {:>3} mph {:>5} hp {:>7} {:?} {} {}",
            e.first_year,
            e.last_year,
            e.top_mph,
            e.power,
            e.price,
            e.kind,
            lng.get(id).unwrap_or("?"),
            if e.enabled { "" } else { "(desativada)" }
        );
    }
    println!("== cargas");
    for c in 0..rt2_sim::cargo::CARGO_COUNT as u32 {
        print!("{c}:{}  ", lng.table_entry("CARGO_TYPES", c).unwrap_or("?"));
    }
    println!();
    println!("== formas do editor (shape -> tipo de prédio: nome)");
    for shape in 24..122usize {
        let ty = rt2_sim::tilemark::shape_type(&data.image, shape);
        let id = if ty >= 38 {
            3010 + u32::from(ty) - 38
        } else {
            920 + u32::from(ty)
        };
        print!("{shape}->{ty}:{}  ", lng.get(id).unwrap_or("?"));
    }
    println!();
    println!("== tabelas do LNG");
    for t in &lng.tables {
        print!("{}@{} ", t.name, t.first_id);
    }
    println!();
    Ok(())
}
