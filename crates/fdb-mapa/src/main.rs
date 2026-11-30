//! `fdb-mapa`: gera o `.MP2` de um cenário a partir de uma receita TOML e de um bloco SRTM,
//! usando só a API pública do editor do motor (o mesmo caminho do editor do jogo).
//!
//! `fdb-mapa <receita.toml> --dem <pasta> --saida <arquivo.MP2> [--pcx <alturas.pcx>]`
//! O jogo original (`RT2_DIR`) fornece as tabelas e o modelo de mapa; nada dele é gravado fora
//! do `.MP2` gerado, que fica fora do Git.

use std::io::Read;
use std::path::PathBuf;

use anyhow::{Context, bail};
use clap::Parser;
use fdb_mapa::{
    Receita, Srtm, altitudes_dos_cantos, altitudes_medias_dos_cantos, pcx_cinza, pixel,
};
use rt2_formats::map::Save;
use rt2_sim::World;
use rt2_sim::data::GameData;
use rt2_sim::editor::{self, PlaceKind};
use rt2_sim::editor_pcx::Pcx;
use rt2_sim::exe::Exe;

/// Classes de terreno do motor (rt2-formats terrain.rs / editor_ui.rs).
const SWAMP: usize = 7;
const WATER: usize = 18;
/// Modelos de mapa sem empresas, na ordem que o editor do jogo tenta (`blank_template`).
const MODELOS: [&str; 3] = [
    "Local Industry.MP2",
    "Sunset and Lonley.MP2",
    "ROBBER Baron.MP2",
];

#[derive(Parser)]
#[command(about = "Gera o .MP2 de um cenário a partir de relevo SRTM e de uma receita TOML")]
struct Args {
    receita: PathBuf,
    /// Pasta com o bloco SRTM (.hgt ou .hgt.gz)
    #[arg(long)]
    dem: PathBuf,
    /// Arquivo .MP2 de saída (fora do Git e fora da pasta do jogo)
    #[arg(long)]
    saida: PathBuf,
    /// Também grava a imagem de alturas (PCX) para importar à mão no editor
    #[arg(long)]
    pcx: Option<PathBuf>,
    #[arg(long, env = "RT2_DIR")]
    game_dir: PathBuf,
    #[arg(long, default_value_t = 1852)]
    semente: u32,
}

fn ler_dem(pasta: &std::path::Path, nome: &str) -> anyhow::Result<Vec<u8>> {
    let p = pasta.join(nome);
    let bruto = std::fs::read(&p).with_context(|| format!("lendo {}", p.display()))?;
    if nome.ends_with(".gz") {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&bruto[..]).read_to_end(&mut out)?;
        Ok(out)
    } else {
        Ok(bruto)
    }
}

fn main() -> anyhow::Result<()> {
    let a = Args::parse();
    if let (Ok(j), Some(dir)) = (a.game_dir.canonicalize(), a.saida.parent())
        && dir.canonicalize().is_ok_and(|d| d.starts_with(&j))
    {
        bail!("a pasta do jogo original é somente leitura");
    }
    let r = Receita::ler(&std::fs::read_to_string(&a.receita)?)?;
    let m = &r.mapa;
    let (ex, ny) = m.metros_por_tile();
    println!(
        "mapa {}x{} tiles, {ex:.0} x {ny:.0} m por tile",
        m.largura, m.altura
    );

    // 1. Relevo nos cantos e imagem de alturas.
    let mut blocos = Vec::new();
    for (arquivo, lat_norte, lon_oeste) in r.relevo.blocos()? {
        blocos.push(Srtm::de_bytes(
            &ler_dem(&a.dem, &arquivo)?,
            r.relevo.amostras,
            lat_norte,
            lon_oeste,
        )?);
    }
    let dem = if blocos.len() == 1 {
        blocos.pop().expect("um bloco")
    } else {
        let n = blocos.len();
        let d = Srtm::mosaico(blocos)?;
        println!(
            "relevo: mosaico de {n} blocos, {}x{} amostras a partir de ({}, {})",
            d.linhas, d.colunas, d.lat_norte, d.lon_oeste
        );
        d
    };
    // Ponto (bilinear) decide água; média da área de um tile dá o relevo (sem ruído de copa).
    let alt_ponto = altitudes_dos_cantos(m, &dem)?;
    let alt = altitudes_medias_dos_cantos(m, &dem, &alt_ponto);
    let (cw, ch) = (m.largura + 1, m.altura + 1);
    let px: Vec<u8> = alt.iter().map(|&h| pixel(h, m)).collect();
    let max = alt.iter().cloned().fold(f64::MIN, f64::max);
    let cortados = px.iter().filter(|&&p| p == 255).count();
    println!(
        "altitude máx. {max:.0} m; {cortados} cantos no teto ({:.0} m)",
        254.0 * f64::from(m.escala_importacao) / 100.0 * m.metros_por_unidade
    );
    let raw_pcx = pcx_cinza(cw, ch, &px);
    if let Some(p) = &a.pcx {
        std::fs::write(p, &raw_pcx)?;
    }

    // 2. Mapa novo a partir de um modelo sem empresas, como o editor do jogo.
    let exe = Exe::from_bytes(std::fs::read(a.game_dir.join("RT2_PLAT.EXE"))?)?;
    let data = GameData::load(&exe)?;
    let modelo = MODELOS
        .iter()
        .find_map(|n| {
            let raw = std::fs::read(a.game_dir.join("maps").join(n)).ok()?;
            Save::parse(&raw).ok()
        })
        .context("nenhum modelo de mapa sem empresas encontrado na instalação")?;
    let novo = editor::new_map(&modelo, m.largura, m.altura, 6, &m.nome);
    let mut w = World::from_save_seeded(&novo, &data, a.semente);
    w.apply(rt2_sim::command::Command::SeedRng(a.semente));

    // 3. Alturas pelo importador do editor (From Image).
    let img = Pcx::parse(&raw_pcx).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    w.editor_import_image(&img, m.escala_importacao);

    // 4. Água, mangue e floresta.
    let canto = |x: i32, y: i32| alt[y as usize * cw + x as usize];
    let media = |x: i32, y: i32| {
        (canto(x, y) + canto(x + 1, y) + canto(x, y + 1) + canto(x + 1, y + 1)) / 4.0
    };
    let (wi, hi) = (m.largura as i32, m.altura as i32);
    let ponto = |x: i32, y: i32| alt_ponto[y as usize * cw + x as usize];
    let agua: Vec<bool> = (0..hi)
        .flat_map(|y| (0..wi).map(move |x| (x, y)))
        .map(|(x, y)| {
            ponto(x, y) <= 0.0
                && ponto(x + 1, y) <= 0.0
                && ponto(x, y + 1) <= 0.0
                && ponto(x + 1, y + 1) <= 0.0
        })
        .collect();
    let e_agua =
        |x: i32, y: i32| x >= 0 && y >= 0 && x < wi && y < hi && agua[(y * wi + x) as usize];
    let p = &r.pintura;
    let (mut n_agua, mut n_mangue, mut n_mata) = (0, 0, 0);
    for y in 0..hi {
        for x in 0..wi {
            if e_agua(x, y) {
                w.editor_paint(x, y, 0, WATER);
                n_agua += 1;
                continue;
            }
            let h = media(x, y);
            let d = p.mangue_distancia_tiles;
            let perto_agua = (-d..=d).any(|dy| (-d..=d).any(|dx| e_agua(x + dx, y + dy)));
            if h <= p.mangue_ate_m && perto_agua {
                w.editor_paint(x, y, 0, SWAMP);
                n_mangue += 1;
                continue;
            }
            let rampa = [
                (canto(x, y) - canto(x + 1, y + 1)).abs(),
                (canto(x + 1, y) - canto(x, y + 1)).abs(),
            ]
            .into_iter()
            .fold(0.0, f64::max)
                / (ex.hypot(ny));
            if h >= p.floresta_acima_m || rampa >= p.floresta_rampa_min {
                w.editor_trees(x, y, 0, 100, p.tipo_arvore);
                n_mata += 1;
            }
        }
    }
    println!("tiles: {n_agua} água, {n_mangue} mangue, {n_mata} com mata");

    // 5. Territórios: o 1º renomeia o território do modelo; os outros são pintados por caixa.
    let terrs = w.editor_territories();
    let mut base = terrs.first().context("modelo sem território")?.clone();
    let mut ids_terr: Vec<(String, u8)> = Vec::new();
    for (i, t) in r.territorios.iter().enumerate() {
        let id = if i == 0 {
            base.name = t.nome.clone();
            w.editor_territory_set(&base)
                .map_err(|e| anyhow::anyhow!("{e:?}"))?;
            base.id
        } else {
            w.editor_territory_add(&t.nome)
                .map_err(|e| anyhow::anyhow!("território {}: {e:?}", t.nome))?
        };
        ids_terr.push((t.nome.clone(), id));
        if let (Some(n), Some(s), Some(o), Some(l)) = (t.norte, t.sul, t.oeste, t.leste) {
            let mut pintados = 0;
            for y in 0..hi {
                for x in 0..wi {
                    let (lat, lon) = m.canto(f64::from(x) + 0.5, f64::from(y) + 0.5);
                    if lat <= n && lat >= s && lon >= o && lon <= l {
                        w.editor_territory_paint(x, y, 0, id);
                        pintados += 1;
                    }
                }
            }
            println!("território {} ({id}): {pintados} tiles", t.nome);
        }
    }

    // 6. Lugares (na terra mais próxima, se o ponto cair na água).
    let mut ids_lugar: Vec<(String, u16)> = Vec::new();
    let mut tiles_lugar: Vec<(String, (i32, i32))> = Vec::new();
    for l in &r.lugares {
        let kind = match l.tipo.as_str() {
            "cidade" => PlaceKind::City,
            "regiao" => PlaceKind::Region,
            "rotulo" => PlaceKind::Label,
            t => bail!("tipo de lugar desconhecido: {t}"),
        };
        let (x0, y0) = m
            .tile(l.lat, l.lon)
            .with_context(|| format!("{} fora do recorte", l.nome))?;
        let alvo = if kind == PlaceKind::Label {
            Some((x0, y0))
        } else {
            (0..=4).find_map(|rr: i32| {
                (-rr..=rr)
                    .flat_map(|dy| (-rr..=rr).map(move |dx| (x0 + dx, y0 + dy)))
                    .find(|&(x, y)| !e_agua(x, y) && x >= 0 && y >= 0 && x < wi && y < hi)
            })
        };
        let (x, y) = alvo.with_context(|| format!("{}: sem terra por perto", l.nome))?;
        let id = w
            .editor_place_add(x, y, kind, &l.nome)
            .map_err(|e| anyhow::anyhow!("{}: {e:?}", l.nome))?;
        ids_lugar.push((l.nome.clone(), id));
        tiles_lugar.push((l.nome.clone(), (x, y)));
        if let (Some(t), Some(mut p)) = (l.tamanho, w.editor_place(id)) {
            p.size = t.min(4);
            w.editor_place_set(&p)
                .map_err(|e| anyhow::anyhow!("{}: {e:?}", l.nome))?;
        }
        let lido = w.editor_place(id).map(|p| p.name).unwrap_or_default();
        println!(
            "lugar {:<20} tile ({x:>3},{y:>3}) alt {:>5.0} m  nome gravado/lido: {lido:?}{}",
            l.nome,
            media(x, y),
            if lido == l.nome {
                ""
            } else {
                "  <-- DIFERENTE"
            }
        );
    }

    // 6b. Indústrias do cenário (na primeira posição livre perto da coordenada ou do lugar).
    if let Some(c) = &r.cenario {
        for ind in &c.industrias {
            let (x0, y0, busca) = match (&ind.perto_de, ind.lat, ind.lon) {
                (Some(nome), _, _) => {
                    let (_, (px, py)) = tiles_lugar
                        .iter()
                        .find(|(n, _)| n == nome)
                        .with_context(|| format!("{}: lugar {nome:?} não existe", ind.nome))?;
                    // Perto de um lugar a busca é curta: o prédio precisa ficar no raio da estação.
                    (px + ind.dx, py + ind.dy, 2)
                }
                (None, Some(lat), Some(lon)) => {
                    let (x, y) = m
                        .tile(lat, lon)
                        .with_context(|| format!("{} fora do recorte", ind.nome))?;
                    (x, y, 8)
                }
                _ => bail!("{}: indique lat/lon ou perto_de", ind.nome),
            };
            let pos = (0..=busca).find_map(|rr: i32| {
                (-rr..=rr)
                    .flat_map(|dy| (-rr..=rr).map(move |dx| (x0 + dx, y0 + dy)))
                    .find(|&(x, y)| w.editor_can_build(x, y, ind.forma))
            });
            match pos {
                Some((x, y)) => {
                    let b = w
                        .editor_build(x, y, ind.forma, 0)
                        .map_err(|e| anyhow::anyhow!("{}: {e:?}", ind.nome))?;
                    let rel = ind
                        .perto_de
                        .as_ref()
                        .and_then(|n| tiles_lugar.iter().find(|(t, _)| t == n))
                        .map(|(n, (px, py))| format!("  ({:+},{:+}) de {n}", x - px, y - py))
                        .unwrap_or_default();
                    println!(
                        "indústria {:<24} forma {:>3} tile ({x:>3},{y:>3}) id {b}{rel}",
                        ind.nome, ind.forma
                    );
                }
                None => println!("indústria {}: SEM LUGAR (forma {})", ind.nome, ind.forma),
            }
        }
    }

    // 7. Ano e gravação (como editor_write do jogo). `World::to_save` reescreve a data a partir do
    // relógio do mundo, então o ano vai no save final.
    w.editor_recompute();
    let mut s = w.to_save();
    editor::set_start_year(&mut s, m.ano_inicial);
    if let Some(c) = &r.cenario {
        cenario(&mut s, c, &data, m.ano_inicial, &ids_lugar, &ids_terr)?;
    }
    rt2_sim::editor_opts::refresh_player_summary(&mut s);
    editor::refresh_preview(&mut s);
    let bytes = s.to_bytes();
    std::fs::write(&a.saida, &bytes)?;
    println!("gravado {} ({} bytes)", a.saida.display(), bytes.len());

    // 8. Ida e volta: o arquivo relido tem os mesmos nomes?
    let relido = Save::parse(&std::fs::read(&a.saida)?)?;
    let w2 = World::from_save_seeded(&relido, &data, a.semente);
    let mut divergentes = 0;
    for (l, p) in r
        .lugares
        .iter()
        .zip(w2.editor_places().iter().filter(|p| p.kind != 255))
    {
        if l.nome != p.name {
            println!("RELEITURA: {:?} -> {:?}", l.nome, p.name);
            divergentes += 1;
        }
    }
    println!(
        "releitura: {} lugares, {divergentes} nome(s) diferente(s); ano {}",
        w2.editor_places().len(),
        editor::start_year(&relido)
    );
    Ok(())
}

/// Locomotivas liberadas, portos, descrição e regras do cenário, aplicados ao save final.
fn cenario(
    s: &mut Save,
    c: &fdb_mapa::Cenario,
    data: &GameData,
    ano: u16,
    lugares: &[(String, u16)],
    terrs: &[(String, u8)],
) -> anyhow::Result<()> {
    use rt2_sim::editor_opts as opts;
    use rt2_sim::scenario::rule::{MessageKind, Rule};

    editor::set_map_description(s, &c.descricao);
    if let Some(v) = c.caixa_jogador {
        editor::set_player_cash(s, v);
        println!("caixa inicial dos jogadores: {v:.0}");
    }
    for e in 0..data.engines.len() {
        opts::set_engine_allowed(s, e, c.locomotivas.contains(&e));
    }
    println!("locomotivas liberadas: {:?}", c.locomotivas);
    let motores: Vec<(bool, u16, u16)> = data
        .engines
        .iter()
        .map(|e| (e.enabled, e.first_year, e.last_year))
        .collect();
    let p = fdb_mapa::progressao(&motores, &c.locomotivas, ano)?;
    println!(
        "locomotivas à venda em {ano}: {:?}; chegam: {:?}; saem de linha: {:?}",
        p.no_inicio, p.chegam, p.saem
    );
    // `cargo_enabled` (`0x5705d5` = estado `+0xed`, um byte por carga; trainstep/supply.rs).
    const CARGAS_ATIVAS: usize = 0xed;
    for &carga in &c.ativar_cargas {
        anyhow::ensure!(
            carga < rt2_sim::cargo::CARGO_COUNT,
            "ativar_cargas: carga {carga} fora da tabela (0..{})",
            rt2_sim::cargo::CARGO_COUNT
        );
        s.state[CARGAS_ATIVAS + carga] = 1;
    }
    let ativas: Vec<usize> = (0..rt2_sim::cargo::CARGO_COUNT)
        .filter(|&k| s.state[CARGAS_ATIVAS + k] != 0)
        .collect();
    println!("cargas ativas: {ativas:?}");
    for &i in &c.permitir {
        anyhow::ensure!(
            i < editor::PERMISSION_COUNT,
            "permitir: restrição {i} fora da faixa (0..{})",
            editor::PERMISSION_COUNT
        );
        editor::set_permission(s, i, true);
    }
    let bloqueadas: Vec<usize> = (0..editor::PERMISSION_COUNT)
        .filter(|&i| !editor::permission(s, i))
        .collect();
    println!("restrições bloqueadas: {bloqueadas:?}");
    for p in &c.portos {
        opts::set_port_annual(s, p.linha, p.anual);
        opts::set_port_supplied(s, p.linha, p.fornece.unwrap_or(opts::NO_CARGO));
        if !p.anual {
            opts::set_port_demanded(s, p.linha, p.demanda.unwrap_or(opts::NO_CARGO));
        }
        opts::set_port_quantity(s, p.linha, p.quantidade);
        println!("porto linha {}: {:?}", p.linha, opts::port(s, p.linha));
    }
    let id_lugar = |n: &str| lugares.iter().find(|(x, _)| x == n).map(|(_, i)| *i);
    for rr in &c.regras {
        let cond = fdb_mapa::resolver_condicao(&rr.condicao, id_lugar)?;
        let mut regra = Rule::from_condition(&cond, rr.gatilho)
            .map_err(|e| anyhow::anyhow!("regra {:?}: {e:?} em {cond:?}", rr.titulo))?;
        regra.title = rr.titulo.clone();
        regra.message = rr.mensagem.clone();
        regra.once = rr.uma_vez;
        regra.message_kind = if rr.jornal {
            MessageKind::Newspaper
        } else {
            MessageKind::Dialog
        };
        if rr.por_empresa {
            regra.per_company = true;
            regra.human_companies = true;
            regra.ai_companies = false;
        }
        if let Some(t) = &rr.territorio {
            let id = terrs
                .iter()
                .find(|(n, _)| n == t)
                .map(|(_, i)| *i)
                .with_context(|| format!("regra {:?}: território {t:?}", rr.titulo))?;
            regra.per_territory = true;
            regra.territory_filter = i16::from(id);
        }
        for &[e, v] in &rr.efeitos {
            let e = usize::try_from(e).context("efeito negativo")?;
            anyhow::ensure!(e < regra.effects[0].len(), "efeito {e} fora da tabela");
            regra.effects[0][e] = i8::try_from(v).context("valor de efeito fora de -128..127")?;
        }
        regra.permanent[0] = true;
        println!("regra {:<28} gatilho {} {:?}", rr.titulo, rr.gatilho, cond);
        s.rules.push(regra.to_file());
    }
    Ok(())
}
