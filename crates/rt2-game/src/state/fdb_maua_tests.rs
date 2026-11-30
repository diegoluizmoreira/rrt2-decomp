//! Ferrovias do Brasil — teste de ponta a ponta do cenário "O sonho de Mauá" pela interface:
//! fundar a empresa, estação em Mauá e em Fragoso, trilho entre elas, avançar o tempo e
//! conferir que as regras do cenário disparam (prazo do decreto, medalha de bronze).
//!
//! Precisa de `RT2_DIR` e de `FDB_MAUA_MP2` (o `.MP2` gerado por `fdb-mapa`, fora do Git);
//! sem eles imprime "skipping" (conta como encerrado cedo, ADR 0006 do projeto).

use std::path::PathBuf;
use std::sync::Arc;

use rt2_render::GameAssets;

use super::*;
use crate::buildtools as bt;
use rt2_sim::build::cmd::BuildCmd;

/// `[0x573d70]`: 0 em jogo, 1/2/3 vitória bronze/prata/ouro, 4 derrota (scenarios.md §5).
const GAME_OVER: u32 = 0x0057_3d70;
/// `empresa + 0x4219`: CompanyVariable1 (scenarios.md §3.5, token 39).
const COMPANY_VAR1: usize = 0x4219;

fn state() -> Option<AppState> {
    state_com_mods(None)
}

/// Como [`state`], com o pacote de mods `mods` (feature `brasil`) aplicado ao carregar as tabelas.
fn state_com_mods(mods: Option<PathBuf>) -> Option<AppState> {
    state_de("FDB_MAUA_MP2", mods)
}

/// O mapa da variável de ambiente `var` (um `.MP2` gerado por `fdb-mapa`), com o pacote de mods
/// `mods` (feature `brasil`).
fn state_de(var: &str, #[allow(unused_variables)] mods: Option<PathBuf>) -> Option<AppState> {
    let install = std::env::var_os("RT2_DIR")
        .map(PathBuf::from)
        .filter(|p| p.join("RT2_PLAT.EXE").is_file())?;
    let mapa = std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_file())?;
    let assets = Arc::new(GameAssets::open(&install).ok()?);
    let art = crate::artwork::load(&assets);
    let init = Init {
        install,
        assets,
        backdrop: art.backdrop,
        icons: art.icons,
        dialogs: art.dialogs,
        config: Config::default(),
        scale: UiScale::default(),
        scale_pinned: true,
        viewport: (1920, 1080),
    };
    let mut s = AppState::new(init);
    #[cfg(feature = "brasil")]
    {
        s.mods = mods;
    }
    s.start(&mapa).ok()?;
    while s.has_dialog() {
        s.close_dialog();
    }
    Some(s)
}

fn game(s: &AppState) -> &GameState {
    match &s.screen {
        Screen::Game(g) => g,
        Screen::Menu(_) => panic!("sem jogo"),
    }
}

fn place(s: &AppState, nome: &str) -> (i32, i32) {
    let p = game(s)
        .world
        .editor_places()
        .into_iter()
        .find(|p| p.name == nome)
        .unwrap_or_else(|| panic!("lugar {nome} não está no mapa"));
    (i32::from(p.x), i32::from(p.y))
}

fn stations(s: &AppState) -> Vec<(i32, i32)> {
    let save = game(s).world.save_ref().unwrap();
    save.stations
        .ordered()
        .filter_map(|r| bt::station_tile(save, r.slot as i32))
        .collect()
}

/// Estação na primeira posição aceita perto de `(x, y)`; devolve o tile.
fn station_near(s: &mut AppState, x: i32, y: i32) -> (i32, i32) {
    assert!(s.show_tool("station", None, None));
    for r in 0..=6 {
        for dy in -r..=r {
            for dx in -r..=r {
                if let Screen::Game(g) = &mut s.screen {
                    g.build.hover = Some((x + dx, y + dy));
                }
                s.recompute_plan();
                if game(s)
                    .build
                    .plan
                    .as_ref()
                    .is_some_and(|p| p.error.is_none())
                {
                    let n0 = stations(s).len();
                    s.tool_commit();
                    let st = stations(s);
                    assert_eq!(st.len(), n0 + 1, "a estação foi construída");
                    while s.has_dialog() {
                        s.close_dialog();
                    }
                    return *st.last().unwrap();
                }
            }
        }
    }
    panic!("nenhum lugar para estação perto de ({x},{y})");
}

fn st_u8(s: &AppState, va: u32) -> u8 {
    (bt::st_i32(game(s).world.save_ref().unwrap(), va) & 0xff) as u8
}

fn company_var1(s: &AppState) -> i32 {
    let save = game(s).world.save_ref().unwrap();
    let co = bt::human_company(save).expect("empresa humana");
    let r = bt::rec(&save.companies, co).expect("registro da empresa");
    r.i32(COMPANY_VAR1)
}

#[test]
fn maua_fragoso_ligadas_no_prazo_disparam_a_regra_do_decreto_e_o_bronze() {
    let Some(mut s) = state() else {
        eprintln!("RT2_DIR / FDB_MAUA_MP2 missing; skipping");
        return;
    };
    assert_eq!(
        s.date_ym(),
        (1852, 1),
        "o cenário começa em janeiro de 1852"
    );
    s.found_with_defaults("Imperial Companhia");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap());
    assert!(co.is_some(), "a empresa foi fundada");

    let (mx, my) = place(&s, "Mauá");
    let (fx, fy) = place(&s, "Fragoso");
    let a = station_near(&mut s, mx, my);
    // Ao sul da vila: na escala de 800 m a Raiz da Serra fica a 2 tiles de Fragoso, e uma
    // estação na própria vila pode ficar mais perto dela (`place_at`, a cidade mais próxima).
    let b = station_near(&mut s, fx - 2, fy + 3);
    let caixa0 = bt::cash(game(&s).world.save_ref().unwrap(), co.unwrap());
    assert!(s.show_tool("track", Some(a), Some(b)));
    let plano = game(&s).build.plan.clone().expect("um plano de trilho");
    assert!(
        plano.error.is_none(),
        "trilho Mauá–Fragoso: {:?}",
        plano.error
    );
    s.apply_tool();
    let caixa1 = bt::cash(game(&s).world.save_ref().unwrap(), co.unwrap());
    eprintln!(
        "estações {a:?} e {b:?}; trilho custou {:.0} (caixa {caixa0:.0} -> {caixa1:.0})",
        plano.cost
    );
    assert!(caixa1 < caixa0, "o trilho foi pago");

    // Até o fim de junho de 1854 a regra "Dentro do prazo do decreto" marca a variável.
    assert_eq!(company_var1(&s), 0);
    while s.date_ym() < (1852, 3) {
        s.advance_days(28);
    }
    assert_eq!(
        company_var1(&s),
        1,
        "regra do decreto disparou (CompanyVariable1 = 1)"
    );
    assert_eq!(st_u8(&s, GAME_OVER), 0, "nenhuma medalha antes de dez/1856");

    // Em dezembro de 1856: sem receita para a prata e sem Raiz da Serra, cai no bronze.
    while s.date_ym() < (1857, 1) && st_u8(&s, GAME_OVER) == 0 {
        s.advance_days(28);
    }
    let fim = st_u8(&s, GAME_OVER);
    eprintln!("fim de jogo em {:?}: estado {fim}", s.date_ym());
    assert!(
        fim == 1 || fim == 2,
        "bronze (ou prata, se houver receita): {fim}"
    );
}

/// `empresa + 0x19e`: cargas transportadas na vida da empresa (CompanyLoadsHauledLifetime).
const COMPANY_LOADS: usize = 0x19e;

fn company_loads(s: &AppState) -> i32 {
    let save = game(s).world.save_ref().unwrap();
    let co = bt::human_company(save).expect("empresa humana");
    bt::rec(&save.companies, co)
        .expect("empresa")
        .i32(COMPANY_LOADS)
}

/// Prédios no raio, oferta anual (`+0xb9`) e demanda (`+0x195`) de cada estação, por id de carga
/// (44 cargas: `+0x169` vem logo depois da tabela de oferta)
/// (`station_recompute_supply_demand`, cargo.md 8).
fn oferta_das_estacoes(s: &AppState) -> Vec<String> {
    let save = game(s).world.save_ref().unwrap();
    save.stations
        .ordered()
        .map(|r| {
            let st = bt::Rec(&r.data);
            let oferta: Vec<String> = (0..44)
                .filter(|&c| st.f32(0xb9 + 4 * c) != 0.0)
                .map(|c| format!("{c}:{:.1}", st.f32(0xb9 + 4 * c)))
                .collect();
            let demanda: Vec<usize> = (0..44).filter(|&c| st.u8(0x195 + c) != 0).collect();
            format!(
                "estação ({},{}): {} prédios no raio; oferta {oferta:?}; demanda {demanda:?}",
                st.i32(0xa),
                st.i32(0xe),
                st.i32(0x41)
            )
        })
        .collect()
}

/// Medição de balanceamento: linha Mauá–Fragoso com a locomotiva liberada rodando até o fim.
/// Imprime capital, custos, cargas e caixa por ano; exige que o trem possa ser comprado.
#[test]
fn com_trem_a_linha_opera_e_o_cenario_termina_com_medalha() {
    let Some(mut s) = state() else {
        eprintln!("RT2_DIR / FDB_MAUA_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Imperial Companhia");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let capital = caixa(&s);
    let (mx, my) = place(&s, "Mauá");
    let (fx, fy) = place(&s, "Fragoso");
    // Estação junto ao porto (2 tiles ao sul da vila de Mauá, onde fdb-mapa põe o porto).
    let a = station_near(&mut s, mx, my + 2);
    // Estação de Fragoso no fundo do vale ao sul da vila: a âncora fica 2 tiles a noroeste do
    // clique, e clicando na própria vila ela cai na encosta da serra (o trilho sobe ~40 u).
    let b = station_near(&mut s, fx - 2, fy + 3);
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(a), Some(b)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "{:?}", plano.error);
    {
        // Perfil do traçado: altura média dos 4 cantos de cada tile (unidades do motor) e os
        // passos com |Δh| ≥ 3 entre tiles vizinhos do caminho.
        let m = &game(&s).world.save_ref().unwrap().map;
        let w = m.width + 1;
        let h = |x: i32, y: i32| {
            let (x, y) = (x as usize, y as usize);
            let e = |xx: usize, yy: usize| f64::from(m.elevation[yy * w + xx]);
            (e(x, y) + e(x + 1, y) + e(x, y + 1) + e(x + 1, y + 1)) / 4.0
        };
        let perfil: Vec<((i32, i32), f64)> = plano
            .tiles
            .iter()
            .map(|&(x, y)| ((x, y), h(x, y)))
            .collect();
        let ingremes: Vec<String> = perfil
            .windows(2)
            .filter(|p| (p[1].1 - p[0].1).abs() >= 3.0)
            .map(|p| format!("{:?}->{:?} {:+.1}", p[0].0, p[1].0, p[1].1 - p[0].1))
            .collect();
        eprintln!(
            "traçado: {} tiles, altura {:.0}..{:.0} u; passos íngremes: {ingremes:?}",
            perfil.len(),
            perfil.iter().map(|p| p.1).fold(f64::MAX, f64::min),
            perfil.iter().map(|p| p.1).fold(f64::MIN, f64::max)
        );
    }
    s.apply_tool();
    let apos_trilho = caixa(&s);
    eprintln!(
        "capital {capital:.0}; estações {:.0}; trilho {:.0}; sobra {apos_trilho:.0}",
        capital - apos_estacoes,
        apos_estacoes - apos_trilho
    );

    let trens0 = game(&s).world.save_ref().unwrap().trains.ordered().count();
    s.open_train_buy();
    let aberto = matches!(game(&s).dialogs.last(), Some(Dialog::TrainBuy { .. }));
    assert!(aberto, "o diálogo de compra abriu (caixa {apos_trilho:.0})");
    assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
    let trens1 = game(&s).world.save_ref().unwrap().trains.ordered().count();
    assert_eq!(trens1, trens0 + 1, "o trem foi comprado");
    while s.has_dialog() {
        s.close_dialog();
    }
    eprintln!("trem comprado; caixa {:.0}", caixa(&s));
    // Torres de água (linha 11, bit 0x800) e de areia (linha 10, bit 0x400) nas duas estações,
    // só se o diálogo de compra as oferece na data: o trem do jogador só reabastece em estação
    // com torre, e sem água ou areia a locomotiva a vapor se arrasta (`motion.rs`, `+0xd7`,
    // `+0xcf`). `FDB_MAUA_TORRE=0` desliga, para medir o efeito.
    if std::env::var_os("FDB_MAUA_TORRE").is_none_or(|v| v != "0") {
        let (ano, mes) = s.date_ym();
        for estacao in [1, 2] {
            let mask = {
                s.with_game(|save, data, _| bt::improvements(data, save, estacao, ano, mes))
                    .unwrap_or_default()
                    .iter()
                    .filter(|i| matches!(i.row, 10 | 11) && i.available && !i.owned)
                    .fold(0u32, |m, i| m | (1 << i.row))
            };
            let antes = caixa(&s);
            if mask != 0 {
                let r = s.issue(BuildCmd::Improve {
                    station: estacao,
                    mask,
                });
                assert!(r.is_ok(), "compra de melhorias: {r:?}");
            }
            let servicos = bt::rec(&game(&s).world.save_ref().unwrap().stations, estacao)
                .map_or(0, |st| st.u32(0x49));
            eprintln!(
                "estação {estacao}: torres compradas {mask:#x}; custo {:.0}; serviços {servicos:#x}",
                antes - caixa(&s)
            );
        }
    }
    if std::env::var_os("FDB_MAUA_TRENS").is_some_and(|v| v == "2") {
        s.open_train_buy();
        assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
        while s.has_dialog() {
            s.close_dialog();
        }
        eprintln!("segundo trem; caixa {:.0}", caixa(&s));
    }
    let trem = {
        let save = game(&s).world.save_ref().unwrap();
        save.trains.ordered().last().unwrap().slot as i32
    };
    let posicao = |s: &AppState| {
        let save = game(s).world.save_ref().unwrap();
        let st = bt::train_stops(save, trem)
            .iter()
            .map(|p| (p.station, p.cargo.clone(), p.wait))
            .collect::<Vec<_>>();
        let t = bt::rec(&save.trains, trem).unwrap();
        // trains.md §1: +0x69 velocidade 16.16, +0x99 parado, +0x9c nos trilhos, +0xe1 células
        // do mês, +0xed quebrado, +0xf2 acidentado, +0xd7 água.
        (
            st,
            format!(
                "vel {:.1} parado {} trilhos {} cel_mes {} quebrado {} acid {} agua {:.0} areia {:.0} parada_atual {} permanencia_min {} chegada {}",
                f64::from(t.i32(0x69)) / 65536.0,
                t.u8(0x99),
                t.u8(0x9c),
                t.i32(0xe1),
                t.u8(0xed),
                t.u8(0xf2),
                t.f32(0xd7),
                t.f32(0xcf),
                t.u8(0x9e),
                t.i32(0x71).wrapping_sub(t.i32(0x6d)),
                t.i32(0x6d)
            ),
            t.u8(0x3b),
        )
    };
    eprintln!("paradas/estado: {:?}", posicao(&s));
    {
        // terrain-track.md: peça de trilho +0x12 = rampa em por mil (min(|g·1000|, 120)).
        let save = game(&s).world.save_ref().unwrap();
        let mut hist = [0usize; 7];
        let mut n = 0;
        for r in save.track_pieces.ordered() {
            let g = usize::from(r.data.get(0x12).copied().unwrap_or(0));
            hist[(g / 20).min(6)] += 1;
            n += 1;
        }
        eprintln!("peças de trilho {n}; rampa por mil em faixas de 20: {hist:?}");
    }

    let mut ano = 1852;
    while s.date_ym() < (1857, 1) && st_u8(&s, GAME_OVER) == 0 {
        s.advance_days(28);
        let (y, m) = s.date_ym();
        // Depois do primeiro mês (oferta das estações já calculada), o jogador aperta "Sugerir"
        // em cada parada do painel do trem; `FDB_MAUA_VAGOES` limita o número de vagões
        // (padrão 4) e `FDB_MAUA_SUGERIR=0` mantém os vagões da compra.
        if (y, m) == (1852, 2) && std::env::var_os("FDB_MAUA_SUGERIR").is_none_or(|v| v != "0") {
            let n: usize = std::env::var("FDB_MAUA_VAGOES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(4);
            for parada in 0..2 {
                let auto = s
                    .with_info(|i| i.auto_consist_for_stop(trem, parada))
                    .unwrap_or_default();
                let mut c = [0xffu8; 6];
                for (slot, v) in c.iter_mut().zip(auto.iter().take(n)) {
                    *slot = *v;
                }
                if !auto.is_empty() {
                    let _ = s.issue(BuildCmd::StopCargo {
                        train: trem,
                        stop: parada as i32,
                        cargo: c,
                    });
                }
            }
            eprintln!("vagões sugeridos: {:?}", posicao(&s).0);
        }
        if y == 1852 && m <= 6 || y == 1853 {
            eprintln!(
                "  {y}-{m}: cargas {} {} {:?}",
                company_loads(&s),
                posicao(&s).1,
                posicao(&s).2
            );
            {
                // Rota corrente do trem (`+0x59` passos; tiles em `route_raw`) e o passo do
                // vagão da frente (`carro +0x11`).
                let save = game(&s).world.save_ref().unwrap();
                let t = bt::rec(&save.trains, trem).unwrap();
                let n = t.i32(0x59).max(0) as usize;
                let cab = bt::rec(&save.pool_70, t.i32(0)).map_or(-1, |c| i32::from(c.i16(0x11)));
                let r = save
                    .train_extras
                    .iter()
                    .find(|e| e.slot == trem as usize)
                    .map(|e| e.route_raw.clone())
                    .unwrap_or_default();
                let tile = |i: usize| {
                    let x = u16::from_le_bytes([r[2 * i], r[2 * i + 1]]);
                    let y = u16::from_le_bytes([r[2 * n + 2 * i], r[2 * n + 2 * i + 1]]);
                    (x, y)
                };
                let ponta = if n > 0 && r.len() >= 4 * n {
                    format!("{:?}..{:?}", tile(0), tile(n - 1))
                } else {
                    String::new()
                };
                let aqui = if cab >= 0 && (cab as usize) < n && r.len() >= 4 * n {
                    format!("{:?}", tile(cab as usize))
                } else {
                    String::new()
                };
                eprintln!("      rota {n} passos {ponta}; frente no passo {cab} {aqui}");
            }
        }
        if y != ano {
            eprintln!(
                "{ano}: cargas {} caixa {:.0} var1 {}",
                company_loads(&s),
                caixa(&s),
                company_var1(&s)
            );
            if ano == 1852 {
                for l in oferta_das_estacoes(&s) {
                    eprintln!("  {l}");
                }
            }
            let espera = crate::overview::station_statuses(game(&s).world.save_ref().unwrap(), 44);
            eprintln!("  em espera (x, y, lotes): {espera:?}");
            ano = y;
        }
    }
    let fim = st_u8(&s, GAME_OVER);
    eprintln!(
        "fim em {:?}: estado {fim}; cargas {}; caixa {:.0}",
        s.date_ym(),
        company_loads(&s),
        caixa(&s)
    );
    assert!(company_loads(&s) > 0, "o trem transportou cargas");
    assert!((1..=3).contains(&fim), "terminou com medalha: {fim}");
}

/// Feature `brasil`: um pacote de mods renomeia a locomotiva 4 ("4-2-0 Prussian") para
/// "Baroneza", e o nome aparece no diálogo de compra de trem; sem o pacote, o nome é o do jogo.
#[cfg(feature = "brasil")]
#[test]
fn pacote_de_mods_renomeia_a_locomotiva_no_dialogo_de_compra() {
    let pasta = std::env::temp_dir().join(format!("fdb-mods-maua-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(
        pasta.join("10-baroneza.toml"),
        "[[engines]]\nid = 4\nname = \"Baroneza\"\n",
    )
    .unwrap();
    let rotulos = |mods: Option<PathBuf>| -> Option<(String, Vec<String>)> {
        let mut s = state_com_mods(mods)?;
        let nome = {
            let data = s.data.as_ref().expect("tabelas carregadas");
            s.engine_name(data, 4)
        };
        // O cenário só libera a locomotiva 4: o diálogo de compra a lista (pede 2 estações).
        s.found_with_defaults("Imperial Companhia");
        while s.has_dialog() {
            s.close_dialog();
        }
        let (mx, my) = place(&s, "Mauá");
        let (fx, fy) = place(&s, "Fragoso");
        station_near(&mut s, mx, my + 2);
        station_near(&mut s, fx - 2, fy + 3);
        s.open_train_buy();
        assert!(
            matches!(game(&s).dialogs.last(), Some(Dialog::TrainBuy { .. })),
            "o diálogo de compra abriu"
        );
        s.update(0.0);
        let labels =
            s.ui.draw_order()
                .into_iter()
                .filter_map(|(_, id)| match &s.ui.node(id).kind {
                    rt2_ui::Kind::Label { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect();
        Some((nome, labels))
    };
    let Some((com, rot_com)) = rotulos(Some(pasta.clone())) else {
        std::fs::remove_dir_all(&pasta).ok();
        eprintln!("skipping: sem RT2_DIR ou FDB_MAUA_MP2");
        return;
    };
    let (sem, rot_sem) = rotulos(None).unwrap();
    std::fs::remove_dir_all(&pasta).ok();
    assert_eq!(com, "Baroneza");
    assert_ne!(sem, "Baroneza");
    assert!(
        rot_com.iter().any(|t| t.contains("Baroneza")),
        "o diálogo de compra mostra o nome do mod: {rot_com:?}"
    );
    assert!(
        rot_sem.iter().any(|t| t.contains(&sem)) && !rot_sem.iter().any(|t| t.contains("Baroneza")),
        "sem o pacote, o nome do jogo: {rot_sem:?}"
    );
    eprintln!("locomotiva 4: sem mods \"{sem}\", com o pacote \"{com}\"");
}

/// Oferta anual da carga `c` na estação de ordem `i` (`+0xb9`, f32 por carga).
#[cfg(feature = "brasil")]
fn oferta(s: &AppState, i: usize, c: usize) -> f32 {
    let save = game(s).world.save_ref().unwrap();
    let r = save.stations.ordered().nth(i).expect("estação");
    bt::Rec(&r.data).f32(0xb9 + 4 * c)
}

/// Feature `brasil`, cadeia produtiva por mod: o engenho (tipo 33) passa a produzir café (21)
/// em vez de açúcar (23). Com as estações de Mauá e de Fragoso construídas e um ano de jogo, a
/// estação de Fragoso — que tem o engenho no raio — oferece café e deixa de oferecer açúcar; o
/// nome da carga trocado pelo pacote aparece no texto da tabela.
#[cfg(feature = "brasil")]
#[test]
fn receita_do_mod_muda_o_que_a_estacao_oferece() {
    const ACUCAR: usize = 23;
    const CAFE: usize = 21;
    let Some(install) = std::env::var_os("RT2_DIR").map(PathBuf::from) else {
        eprintln!("skipping: sem RT2_DIR");
        return;
    };
    let Some(exe) = std::fs::read(install.join("RT2_PLAT.EXE"))
        .ok()
        .and_then(|b| rt2_sim::exe::Exe::from_bytes(b).ok())
    else {
        eprintln!("skipping: sem RT2_PLAT.EXE");
        return;
    };
    // Todo slot do engenho que produz açúcar passa a produzir café (nos dois conjuntos).
    let tabelas = GameData::load(&exe).unwrap();
    let mut toml = String::from("[[industrias]]\nid = 33\n");
    for (k, sl) in tabelas.industries[0][33].slots.iter().enumerate() {
        if usize::from(sl.output) == ACUCAR {
            toml.push_str(&format!(
                "[[industrias.saidas]]\nslot = {k}\nproduto = {CAFE}\n"
            ));
        }
    }
    assert!(toml.contains("saidas"), "o engenho produz açúcar no jogo");
    toml.push_str(&format!(
        "[[cargas]]\nid = {CAFE}\nnome = \"Café em grão\"\n"
    ));
    let pasta = std::env::temp_dir().join(format!("fdb-mods-receita-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("20-receita.toml"), &toml).unwrap();

    let medir = |mods: Option<PathBuf>| -> Option<(f32, f32, String)> {
        let mut s = state_com_mods(mods)?;
        s.found_with_defaults("Imperial Companhia");
        while s.has_dialog() {
            s.close_dialog();
        }
        let (mx, my) = place(&s, "Mauá");
        let (fx, fy) = place(&s, "Fragoso");
        station_near(&mut s, mx, my + 2);
        station_near(&mut s, fx - 2, fy + 3);
        while s.date_ym() < (1853, 2) {
            s.advance_days(28);
        }
        let nome = s.texts.table("CARGO_TYPES", CAFE as u32, "?");
        Some((oferta(&s, 1, ACUCAR), oferta(&s, 1, CAFE), nome))
    };
    let Some((acucar_mod, cafe_mod, nome_mod)) = medir(Some(pasta.clone())) else {
        std::fs::remove_dir_all(&pasta).ok();
        eprintln!("skipping: sem FDB_MAUA_MP2");
        return;
    };
    let (acucar, cafe, nome) = medir(None).unwrap();
    std::fs::remove_dir_all(&pasta).ok();
    eprintln!(
        "Fragoso em 1853-02: sem mod açúcar {acucar:.1}, café {cafe:.1} (\"{nome}\"); \
         com a receita açúcar {acucar_mod:.1}, café {cafe_mod:.1} (\"{nome_mod}\")"
    );
    assert!(acucar > 0.0 && cafe == 0.0, "sem mod: o engenho dá açúcar");
    assert!(cafe_mod > 0.0, "com a receita: Fragoso oferece café");
    assert_eq!(acucar_mod, 0.0, "com a receita: nada de açúcar");
    assert_eq!(nome_mod, "Café em grão");
    assert_ne!(nome, "Café em grão");
}

/// Capítulo 2 ("O caminho do café", `FDB_DPII_MP2`): estação junto ao porto da Corte e em
/// Queimados, trilho entre elas antes de março de 1858 — a regra da inauguração marca a variável
/// e, sem trem (sem carga), o capítulo termina em dezembro de 1864 com bronze. Imprime o custo do
/// trilho e o caixa (balanceamento, D-038).
#[test]
fn dpii_corte_queimados_no_prazo_dispara_a_regra_e_o_bronze() {
    let Some(mut s) = state_de("FDB_DPII_MP2", None) else {
        eprintln!("RT2_DIR / FDB_DPII_MP2 missing; skipping");
        return;
    };
    assert_eq!(s.date_ym().0, 1855, "o capítulo começa em 1855");
    s.found_with_defaults("Estrada de Ferro D. Pedro II");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let capital = caixa(&s);
    let (cx, cy) = place(&s, "Corte");
    let (qx, qy) = place(&s, "Queimados");
    // O porto (forma 86) fica 7 tiles ao norte do ponto da Corte; a estação vai entre os dois.
    let a = station_near(&mut s, cx, cy - 4);
    let b = station_near(&mut s, qx, qy);
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(a), Some(b)));
    let plano = game(&s).build.plan.clone().expect("um plano de trilho");
    assert!(
        plano.error.is_none(),
        "trilho Corte–Queimados: {:?}",
        plano.error
    );
    s.apply_tool();
    let apos_trilho = caixa(&s);
    eprintln!(
        "capital {capital:.0}; estações {a:?} {b:?} custaram {:.0}; trilho {:.0}; sobra {apos_trilho:.0}",
        capital - apos_estacoes,
        apos_estacoes - apos_trilho
    );
    assert!(
        apos_trilho > 0.0,
        "a empresa ainda pode comprar um trem (caixa > 0)"
    );
    for linha in oferta_das_estacoes(&s) {
        eprintln!("  {linha}");
    }
    assert_eq!(company_var1(&s), 0);
    while s.date_ym() < (1855, 3) {
        s.advance_days(28);
    }
    assert_eq!(company_var1(&s), 1, "regra da inauguração disparou");
    while s.date_ym() < (1865, 1) && st_u8(&s, GAME_OVER) == 0 {
        s.advance_days(28);
    }
    let fim = st_u8(&s, GAME_OVER);
    eprintln!("fim de jogo em {:?}: estado {fim}", s.date_ym());
    assert_eq!(fim, 1, "sem carga: bronze");
}

/// Opera a linha já construída como o teste com trem de Mauá: compra um trem pelo diálogo, torres
/// de água e areia nas estações 1 e 2 (se oferecidas), "Suggest" (até 4 vagões) em cada parada
/// depois do primeiro mês e avança até `fim` ou até o fim de jogo. Imprime cargas e caixa por
/// ano; devolve `(cargas, estado de fim de jogo)`.
fn operar_com_um_trem(s: &mut AppState, co: i32, fim: (i32, i32)) -> (i32, u8) {
    operar_com_um_trem_e(s, co, fim, |_| {})
}

/// Como `operar_com_um_trem`, chamando `a_cada_mes` depois de cada mês (obras durante a partida).
fn operar_com_um_trem_e(
    s: &mut AppState,
    co: i32,
    fim: (i32, i32),
    mut a_cada_mes: impl FnMut(&mut AppState),
) -> (i32, u8) {
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    s.open_train_buy();
    assert!(
        matches!(game(s).dialogs.last(), Some(Dialog::TrainBuy { .. })),
        "o diálogo de compra abriu"
    );
    assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
    while s.has_dialog() {
        s.close_dialog();
    }
    let (ano0, mes0) = s.date_ym();
    for estacao in [1, 2] {
        let mask = s
            .with_game(|save, data, _| bt::improvements(data, save, estacao, ano0, mes0))
            .unwrap_or_default()
            .iter()
            .filter(|i| matches!(i.row, 10 | 11) && i.available && !i.owned)
            .fold(0u32, |m, i| m | (1 << i.row));
        if mask != 0 {
            assert!(
                s.issue(BuildCmd::Improve {
                    station: estacao,
                    mask
                })
                .is_ok()
            );
        }
    }
    eprintln!("trem e torres; caixa {:.0}", caixa(s));
    let trem = game(s)
        .world
        .save_ref()
        .unwrap()
        .trains
        .ordered()
        .last()
        .unwrap()
        .slot as i32;
    let mut sugerido = false;
    let mut ano = ano0;
    while s.date_ym() < fim && st_u8(s, GAME_OVER) == 0 {
        s.advance_days(28);
        a_cada_mes(s);
        if std::env::var_os("FDB_TRACE_TREM").is_some() {
            let save = game(s).world.save_ref().unwrap();
            if let Some(r) = save.trains.ordered().last() {
                let t = bt::Rec(&r.data);
                eprintln!(
                    "  {:?} vel {:.1} parado {} água {:.0} areia {:.0} quebrado {} estado {} parada {}",
                    s.date_ym(),
                    f64::from(t.i32(0x69)) / 65536.0,
                    t.u8(0x99),
                    t.f32(0xd7),
                    t.f32(0xcf),
                    t.u8(0xed),
                    t.u8(0xbc),
                    t.u8(0x45)
                );
            }
        }
        if !sugerido {
            for parada in 0..2 {
                let auto = s
                    .with_info(|i| i.auto_consist_for_stop(trem, parada))
                    .unwrap_or_default();
                let mut c = [0xffu8; 6];
                for (slot, v) in c.iter_mut().zip(auto.iter().take(4)) {
                    *slot = *v;
                }
                if !auto.is_empty() {
                    let _ = s.issue(BuildCmd::StopCargo {
                        train: trem,
                        stop: parada as i32,
                        cargo: c,
                    });
                }
            }
            sugerido = true;
        }
        let y = s.date_ym().0;
        if y != ano {
            eprintln!(
                "{ano}: cargas {} caixa {:.0} var1 {}",
                company_loads(s),
                caixa(s),
                company_var1(s)
            );
            if std::env::var_os("FDB_TRACE_TREM").is_some() {
                for e in oferta_das_estacoes(s).into_iter().chain(lotes_esperando(s)) {
                    eprintln!("  {e}");
                }
            }
            ano = y;
        }
    }
    (company_loads(s), st_u8(s, GAME_OVER))
}

/// Capítulo 2 com um trem na linha Corte–Queimados (açúcar do engenho para o porto): mede as
/// cargas até dezembro de 1864 e confere que o capítulo termina com medalha (balanceamento,
/// D-039).
#[test]
fn dpii_com_trem_corte_queimados_termina_com_medalha() {
    let Some(mut s) = state_de("FDB_DPII_MP2", None) else {
        eprintln!("RT2_DIR / FDB_DPII_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Estrada de Ferro D. Pedro II");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let (cx, cy) = place(&s, "Corte");
    let (qx, qy) = place(&s, "Queimados");
    let a = station_near(&mut s, cx, cy - 4);
    let b = station_near(&mut s, qx, qy);
    assert!(s.show_tool("track", Some(a), Some(b)));
    s.apply_tool();
    let (cargas, fim) = operar_com_um_trem(&mut s, co, (1865, 1));
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert!(cargas > 0, "o trem transportou cargas");
    assert!((1..=3).contains(&fim), "terminou com medalha: {fim}");
}

/// Capítulo 2, ouro com a estratégia em etapas: Corte–Queimados no início, um segundo trem em 1857 (com uma
/// debênture) e, em junho de 1861, a extensão por Belém até Barra do Piraí, paga com o lucro e
/// outra debênture. O ouro pede Barra do Piraí ligada e 16 cargas até dezembro de 1864 (D-039,
/// D-054).
#[test]
fn dpii_em_etapas_ate_barra_do_pirai_termina_com_ouro() {
    let Some(mut s) = state_de("FDB_DPII_MP2", None) else {
        eprintln!("RT2_DIR / FDB_DPII_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Estrada de Ferro D. Pedro II");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let (cx, cy) = place(&s, "Corte");
    let (qx, qy) = place(&s, "Queimados");
    let corte = station_near(&mut s, cx, cy - 4);
    let queimados = station_near(&mut s, qx, qy);
    assert!(s.show_tool("track", Some(corte), Some(queimados)));
    s.apply_tool();
    let debenture = |s: &mut AppState| {
        s.fin_act(super::dialogs::fin::FinAct::Bond, co);
        let ok = s.fin_activated(super::dialogs::fin::A_FIN_OK);
        while s.has_dialog() {
            s.close_dialog();
        }
        eprintln!("debênture: {ok}; caixa {:.0}", caixa(s));
    };
    let ligar = |s: &mut AppState, de: (i32, i32), nome: &str| -> (i32, i32) {
        let (x, y) = place(s, nome);
        let e = station_near(s, x, y);
        let antes = caixa(s);
        assert!(s.show_tool("track", Some(de), Some(e)));
        let plano = game(s).build.plan.clone().expect("plano");
        assert!(plano.error.is_none(), "{nome}: {:?}", plano.error);
        s.apply_tool();
        eprintln!(
            "trilho até {nome}: {:.0}; caixa {:.0}",
            antes - caixa(s),
            caixa(s)
        );
        e
    };
    let mut segundo = false;
    let mut estendido = false;
    let (cargas, fim) = operar_com_um_trem_e(&mut s, co, (1865, 1), |s| {
        if !segundo && s.date_ym() >= (1857, 1) {
            debenture(s);
            s.open_train_buy();
            assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
            while s.has_dialog() {
                s.close_dialog();
            }
            eprintln!("segundo trem; caixa {:.0}", caixa(s));
            segundo = true;
        }
        if !estendido && s.date_ym() >= (1861, 6) {
            debenture(s);
            let belem = ligar(s, queimados, "Belém");
            ligar(s, belem, "Barra do Piraí");
            estendido = true;
        }
    });
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert!(estendido, "a extensão foi construída");
    assert_eq!(fim, 3, "terminou com ouro");
}

/// `economy_state` (`0x570717`, 0 depressão .. 4 boom; cargo.md 9).
const ECONOMY_STATE: u32 = 0x0057_0717;

/// Capítulo 2, evento de época: em setembro de 1864 a regra da crise (quebra da Casa Souto,
/// D-056), no fim do mês, baixa o estado econômico em 1 (efeito simulado, D-057).
#[test]
fn dpii_crise_de_1864_baixa_o_estado_economico() {
    let Some(mut s) = state_de("FDB_DPII_MP2", None) else {
        eprintln!("RT2_DIR / FDB_DPII_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Estrada de Ferro D. Pedro II");
    while s.has_dialog() {
        s.close_dialog();
    }
    // A regra roda no fim de setembro, depois do passo semestral do motor (início de setembro).
    while s.date_ym() < (1864, 9) || game(&s).world.date().day < 28 {
        s.advance_days(1);
        s.poll_world();
        while s.has_dialog() {
            s.close_dialog();
        }
    }
    let antes = st_u8(&s, ECONOMY_STATE);
    while s.date_ym() < (1864, 10) {
        s.advance_days(1);
        s.poll_world();
    }
    let depois = st_u8(&s, ECONOMY_STATE);
    let jornal = game(&s).dialogs.iter().any(|d| {
        matches!(d, Dialog::Newspaper { headline, sub, body }
            if [headline, sub, body].iter().any(|t| t.contains("Souto")))
    });
    eprintln!("estado econômico: {antes} -> {depois}; jornal: {jornal}");
    assert_eq!(
        depois,
        antes.saturating_sub(1),
        "a crise baixou o estado em 1"
    );
    assert!(jornal, "a notícia saiu no jornal");
}

/// Capítulo 3 ("O açúcar de Pernambuco", `FDB_RECIFE_MP2`): estação de Cinco Pontas junto ao
/// porto e a do Cabo junto ao engenho, trilho antes de fevereiro de 1858 — a regra da
/// inauguração marca a variável e, sem trem, o capítulo termina em dezembro de 1862 com bronze.
#[test]
fn recife_cinco_pontas_cabo_no_prazo_dispara_a_regra_e_o_bronze() {
    let Some(mut s) = state_de("FDB_RECIFE_MP2", None) else {
        eprintln!("RT2_DIR / FDB_RECIFE_MP2 missing; skipping");
        return;
    };
    assert_eq!(s.date_ym().0, 1855, "o capítulo começa em 1855");
    s.found_with_defaults("Recife and São Francisco");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let capital = caixa(&s);
    let (px, py) = place(&s, "Cinco Pontas");
    let (cx, cy) = place(&s, "Cabo");
    // O porto (forma 87) fica na costa ~8 tiles ao sul de Cinco Pontas (D-053); este clique pega o
    // porto no raio e tem rota. No Cabo, a estação fica a oeste da vila (no centro, cercada).
    let a = station_near(&mut s, px - 2, py + 8);
    let b = station_near(&mut s, cx - 4, cy);
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(a), Some(b)));
    let plano = game(&s).build.plan.clone().expect("um plano de trilho");
    assert!(
        plano.error.is_none(),
        "trilho Cinco Pontas–Cabo: {:?}",
        plano.error
    );
    s.apply_tool();
    let apos_trilho = caixa(&s);
    eprintln!(
        "capital {capital:.0}; estações {a:?} {b:?} custaram {:.0}; trilho {:.0}; sobra {apos_trilho:.0}",
        capital - apos_estacoes,
        apos_estacoes - apos_trilho
    );
    assert!(
        apos_trilho > 0.0,
        "a empresa ainda pode comprar um trem (caixa > 0)"
    );
    for linha in oferta_das_estacoes(&s) {
        eprintln!("  {linha}");
    }
    while s.date_ym() < (1855, 3) {
        s.advance_days(28);
    }
    assert_eq!(company_var1(&s), 1, "regra da inauguração disparou");
    while s.date_ym() < (1863, 1) && st_u8(&s, GAME_OVER) == 0 {
        s.advance_days(28);
    }
    let fim = st_u8(&s, GAME_OVER);
    eprintln!("fim de jogo em {:?}: estado {fim}", s.date_ym());
    assert_eq!(fim, 1, "sem carga: bronze");
}

/// Capítulo 3 com um trem na linha Cinco Pontas–Cabo (açúcar do engenho para o porto): mede as
/// cargas até dezembro de 1862 e confere que termina com medalha (balanceamento, D-052).
#[test]
fn recife_com_trem_cinco_pontas_cabo_termina_com_medalha() {
    let Some(mut s) = state_de("FDB_RECIFE_MP2", None) else {
        eprintln!("RT2_DIR / FDB_RECIFE_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Recife and São Francisco");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let (px, py) = place(&s, "Cinco Pontas");
    let (cx, cy) = place(&s, "Cabo");
    let a = station_near(&mut s, px - 2, py + 8);
    let b = station_near(&mut s, cx - 4, cy);
    assert!(s.show_tool("track", Some(a), Some(b)));
    s.apply_tool();
    let (cargas, fim) = operar_com_um_trem(&mut s, co, (1863, 1));
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert!(cargas > 0, "o trem transportou cargas");
    assert!((1..=3).contains(&fim), "terminou com medalha: {fim}");
}

/// Lotes esperando em cada estação (`+0x61`, u16 por carga) e paradas/vagões de cada trem —
/// diagnóstico de balanceamento.
fn lotes_esperando(s: &AppState) -> Vec<String> {
    let save = game(s).world.save_ref().unwrap();
    save.stations
        .ordered()
        .map(|r| {
            let st = bt::Rec(&r.data);
            let l: Vec<String> = (0..44)
                .filter(|&c| st.u16(0x61 + 2 * c) != 0)
                .map(|c| format!("{c}:{}", st.u16(0x61 + 2 * c)))
                .collect();
            format!("estação {}: lotes esperando {l:?}", st.i32(0))
        })
        .collect()
}

/// Capítulo 3, medição do ouro com a estratégia em etapas: trilho até o Cabo e Escada no início
/// (com uma debênture), um trem no trecho Cinco Pontas–Cabo e, em junho de 1861, a extensão por
/// Ribeirão até Una paga com o lucro. O ouro pede Una ligada e 16 cargas até dezembro de 1862
/// (D-049, D-052, D-054).
#[test]
fn recife_em_etapas_ate_una_termina_com_ouro() {
    let Some(mut s) = state_de("FDB_RECIFE_MP2", None) else {
        eprintln!("RT2_DIR / FDB_RECIFE_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Recife and São Francisco");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let (px, py) = place(&s, "Cinco Pontas");
    let cinco_pontas = station_near(&mut s, px - 2, py + 8);
    let ligar = |s: &mut AppState, de: (i32, i32), nome: &str| -> (i32, i32) {
        let (x, y) = place(s, nome);
        // No Cabo, a oeste da vila: a estação no centro fica cercada pelas casas (800 m/tile).
        let dx = if nome == "Cabo" { -4 } else { 0 };
        let e = station_near(s, x + dx, y);
        let antes = caixa(s);
        assert!(s.show_tool("track", Some(de), Some(e)));
        let plano = game(s).build.plan.clone().expect("plano");
        assert!(plano.error.is_none(), "{nome}: {:?}", plano.error);
        s.apply_tool();
        eprintln!(
            "trilho até {nome}: {:.0}; caixa {:.0}",
            antes - caixa(s),
            caixa(s)
        );
        e
    };
    let cabo = ligar(&mut s, cinco_pontas, "Cabo");
    // Debênture de 500 mil (D-054).
    s.fin_act(super::dialogs::fin::FinAct::Bond, co);
    assert!(
        s.fin_activated(super::dialogs::fin::A_FIN_OK),
        "debênture emitida"
    );
    while s.has_dialog() {
        s.close_dialog();
    }
    let escada = ligar(&mut s, cabo, "Escada");
    let mut estendido = false;
    let mut segundo = false;
    let (cargas, fim) = operar_com_um_trem_e(&mut s, co, (1863, 1), |s| {
        // Segundo trem em 1856 (D-052: o ouro pede mais carga do que um trem faz).
        if !segundo && s.date_ym() >= (1856, 1) {
            s.open_train_buy();
            assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
            while s.has_dialog() {
                s.close_dialog();
            }
            segundo = true;
        }
        if !estendido && s.date_ym() >= (1861, 6) {
            let ribeirao = ligar(s, escada, "Ribeirão");
            ligar(s, ribeirao, "Una");
            estendido = true;
        }
    });
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert!(estendido, "a extensão foi construída");
    assert_eq!(fim, 3, "terminou com ouro");
}

/// Capítulo 4 ("A subida da serra", `FDB_SPR_MP2`): estação junto ao porto de Santos, estação em
/// Jundiaí e o trilho pela Serra do Mar no início; um trem até o fim de 1868. A regra da
/// inauguração (até 02/1867) marca a variável; o capítulo termina com medalha (D-061, D-067).
#[test]
fn spr_santos_jundiai_com_trem_termina_com_medalha() {
    let Some(mut s) = state_de("FDB_SPR_MP2", None) else {
        eprintln!("RT2_DIR / FDB_SPR_MP2 missing; skipping");
        return;
    };
    assert_eq!(s.date_ym().0, 1860, "o capítulo começa em 1860");
    s.found_with_defaults("São Paulo Railway");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let capital = caixa(&s);
    let (jx, jy) = place(&s, "Jundiaí");
    // O porto fica na orla da baía, ~9 tiles ao sul do rótulo de Santos (D-064).
    let santos = station_near(&mut s, 81, 128);
    let jundiai = station_near(&mut s, jx, jy);
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(santos), Some(jundiai)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "{:?}", plano.error);
    s.apply_tool();
    eprintln!(
        "capital {capital:.0}; estações {:.0}; trilho {:.0}; sobra {:.0}",
        capital - apos_estacoes,
        apos_estacoes - caixa(&s),
        caixa(&s)
    );
    for e in oferta_das_estacoes(&s) {
        eprintln!("{e}");
    }
    let (cargas, fim) = operar_com_um_trem(&mut s, co, (1869, 1));
    eprintln!(
        "fim em {:?}: estado {fim}; cargas {cargas}; var1 {}",
        s.date_ym(),
        company_var1(&s)
    );
    assert_eq!(company_var1(&s), 1, "a regra da inauguração disparou");
    assert!((1..=3).contains(&fim), "terminou com medalha: {fim}");
}

/// Capítulo 4, ouro: a linha Santos–Jundiaí e uma estação intermediária em São Paulo no início e,
/// em janeiro de 1861, uma debênture e um segundo trem. O ouro pede a linha até 02/1867 e 16 cargas
/// até 12/1868 (D-061, D-067, D-054).
#[test]
fn spr_com_dois_trens_termina_com_ouro() {
    let Some(mut s) = state_de("FDB_SPR_MP2", None) else {
        eprintln!("RT2_DIR / FDB_SPR_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("São Paulo Railway");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let (jx, jy) = place(&s, "Jundiaí");
    let santos = station_near(&mut s, 81, 128);
    let jundiai = station_near(&mut s, jx, jy);
    assert!(s.show_tool("track", Some(santos), Some(jundiai)));
    s.apply_tool();
    // Estação intermediária em São Paulo (passageiros e correio da cidade), ligada a Jundiaí; o
    // segundo trem atende Santos–São Paulo.
    let (px, py) = place(&s, "São Paulo");
    let sao_paulo = station_near(&mut s, px - 2, py + 2);
    assert!(s.show_tool("track", Some(sao_paulo), Some(jundiai)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "São Paulo: {:?}", plano.error);
    s.apply_tool();
    for e in oferta_das_estacoes(&s) {
        eprintln!("{e}");
    }
    let mut segundo = false;
    let (cargas, fim) = operar_com_um_trem_e(&mut s, co, (1869, 1), |s| {
        if !segundo && s.date_ym() >= (1861, 1) {
            s.fin_act(super::dialogs::fin::FinAct::Bond, co);
            assert!(s.fin_activated(super::dialogs::fin::A_FIN_OK), "debênture");
            while s.has_dialog() {
                s.close_dialog();
            }
            s.open_train_buy();
            assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
            while s.has_dialog() {
                s.close_dialog();
            }
            eprintln!("debênture e segundo trem; caixa {:.0}", caixa(s));
            segundo = true;
        }
    });
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert_eq!(fim, 3, "terminou com ouro");
}

/// Capítulo 1, ouro com a estratégia de dois trens: Mauá–Fragoso e Fragoso–Raiz da Serra no
/// início, um trem Mauá–Fragoso e, em 1853, um segundo trem. O ouro pede a Raiz da Serra ligada e
/// 24 cargas até 12/1856 (D-027, D-066).
#[test]
fn maua_com_dois_trens_ate_a_raiz_da_serra_termina_com_ouro() {
    let Some(mut s) = state() else {
        eprintln!("RT2_DIR / FDB_MAUA_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Imperial Companhia");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let (mx, my) = place(&s, "Mauá");
    let (fx, fy) = place(&s, "Fragoso");
    let (rx, ry) = place(&s, "Raiz da Serra");
    let maua = station_near(&mut s, mx, my + 2);
    let fragoso = station_near(&mut s, fx - 2, fy + 3);
    assert!(s.show_tool("track", Some(maua), Some(fragoso)));
    s.apply_tool();
    let raiz = station_near(&mut s, rx, ry - 1);
    assert!(s.show_tool("track", Some(fragoso), Some(raiz)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "Raiz da Serra: {:?}", plano.error);
    s.apply_tool();
    let mut segundo = false;
    let (cargas, fim) = operar_com_um_trem_e(&mut s, co, (1857, 1), |s| {
        if !segundo && s.date_ym() >= (1853, 1) {
            s.open_train_buy();
            assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
            while s.has_dialog() {
                s.close_dialog();
            }
            segundo = true;
        }
    });
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert_eq!(fim, 3, "terminou com ouro");
}

/// Capítulo 5 ("O café do Oeste", `FDB_PAULISTA_MP2`): estação em Jundiaí junto aos armazéns da
/// SPR e em Campinas junto à fazenda; trilho e um trem até o fim de 1876 (D-073, D-077).
#[test]
fn paulista_jundiai_campinas_com_trem_termina_com_medalha() {
    let Some(mut s) = state_de("FDB_PAULISTA_MP2", None) else {
        eprintln!("RT2_DIR / FDB_PAULISTA_MP2 missing; skipping");
        return;
    };
    assert_eq!(s.date_ym().0, 1870, "o capítulo começa em 1870");
    s.found_with_defaults("Companhia Paulista");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let capital = caixa(&s);
    let (jx, jy) = place(&s, "Jundiaí");
    let (cx, cy) = place(&s, "Campinas");
    let jundiai = station_near(&mut s, jx + 2, jy + 1);
    let campinas = station_near(&mut s, cx - 1, cy + 1);
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(jundiai), Some(campinas)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "{:?}", plano.error);
    s.apply_tool();
    eprintln!(
        "capital {capital:.0}; estações {:.0}; trilho {:.0}; sobra {:.0}",
        capital - apos_estacoes,
        apos_estacoes - caixa(&s),
        caixa(&s)
    );
    for e in oferta_das_estacoes(&s) {
        eprintln!("{e}");
    }
    let (cargas, fim) = operar_com_um_trem(&mut s, co, (1877, 1));
    eprintln!(
        "fim em {:?}: estado {fim}; cargas {cargas}; var1 {}",
        s.date_ym(),
        company_var1(&s)
    );
    assert_eq!(company_var1(&s), 1, "a regra da inauguração disparou");
    assert!((1..=3).contains(&fim), "terminou com medalha: {fim}");
}

/// Capítulo 5, ouro: Jundiaí–Campinas no início, segundo trem em 1871 e, em 1874, a extensão por
/// Americana e Limeira até Rio Claro, paga com o lucro e uma debênture (D-075, D-077).
#[test]
fn paulista_em_etapas_ate_rio_claro_termina_com_ouro() {
    let Some(mut s) = state_de("FDB_PAULISTA_MP2", None) else {
        eprintln!("RT2_DIR / FDB_PAULISTA_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Companhia Paulista");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let (jx, jy) = place(&s, "Jundiaí");
    let (cx, cy) = place(&s, "Campinas");
    let jundiai = station_near(&mut s, jx + 2, jy + 1);
    let campinas = station_near(&mut s, cx - 1, cy + 1);
    assert!(s.show_tool("track", Some(jundiai), Some(campinas)));
    s.apply_tool();
    let ligar = |s: &mut AppState, de: (i32, i32), nome: &str| -> (i32, i32) {
        let (x, y) = place(s, nome);
        // Em Limeira, ao sul da vila: no centro a estação fica cercada pelas casas.
        let dy = if nome == "Limeira" { 3 } else { 0 };
        let e = station_near(s, x, y + dy);
        let antes = caixa(s);
        assert!(s.show_tool("track", Some(de), Some(e)));
        let plano = game(s).build.plan.clone().expect("plano");
        assert!(plano.error.is_none(), "{nome}: {:?}", plano.error);
        s.apply_tool();
        eprintln!(
            "trilho até {nome}: {:.0}; caixa {:.0}",
            antes - caixa(s),
            caixa(s)
        );
        e
    };
    let mut segundo = false;
    let mut estendido = false;
    let (cargas, fim) = operar_com_um_trem_e(&mut s, co, (1877, 1), |s| {
        if !segundo && s.date_ym() >= (1871, 1) {
            s.open_train_buy();
            assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
            while s.has_dialog() {
                s.close_dialog();
            }
            segundo = true;
        }
        if !estendido && s.date_ym() >= (1874, 1) {
            s.fin_act(super::dialogs::fin::FinAct::Bond, co);
            let _ = s.fin_activated(super::dialogs::fin::A_FIN_OK);
            while s.has_dialog() {
                s.close_dialog();
            }
            let americana = ligar(s, campinas, "Americana");
            let limeira = ligar(s, americana, "Limeira");
            ligar(s, limeira, "Rio Claro");
            estendido = true;
        }
    });
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert!(estendido, "a extensão foi construída");
    assert_eq!(fim, 3, "terminou com ouro");
}

/// Estação na borda de uma vila (perto da fazenda posta em `dx -1, dy +2` pelo fdb-mapa): no centro
/// a estação pode ficar cercada pelas casas e sem rota (capítulos 3 e 5).
fn estacao_na_borda(s: &mut AppState, nome: &str) -> (i32, i32) {
    let (x, y) = place(s, nome);
    station_near(s, x, y + 3)
}

/// Capítulo 6 ("O café da Mata", `FDB_LEOPOLDINA_MP2`): estação em Porto Novo junto aos armazéns da
/// D. Pedro II e em Volta Grande junto à fazenda; trilho e um trem até o fim de 1877 (D-084, D-088).
#[test]
fn leopoldina_porto_novo_volta_grande_com_trem_termina_com_medalha() {
    let Some(mut s) = state_de("FDB_LEOPOLDINA_MP2", None) else {
        eprintln!("RT2_DIR / FDB_LEOPOLDINA_MP2 missing; skipping");
        return;
    };
    assert_eq!(s.date_ym().0, 1873, "o capítulo começa em 1873");
    s.found_with_defaults("E. F. Leopoldina");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let capital = caixa(&s);
    let (px, py) = place(&s, "Porto Novo do Cunha");
    let porto_novo = station_near(&mut s, px + 2, py - 1);
    let volta_grande = estacao_na_borda(&mut s, "Volta Grande");
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(porto_novo), Some(volta_grande)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "{:?}", plano.error);
    s.apply_tool();
    eprintln!(
        "capital {capital:.0}; estações {:.0}; trilho {:.0}; sobra {:.0}",
        capital - apos_estacoes,
        apos_estacoes - caixa(&s),
        caixa(&s)
    );
    for e in oferta_das_estacoes(&s) {
        eprintln!("{e}");
    }
    let (cargas, fim) = operar_com_um_trem(&mut s, co, (1878, 1));
    eprintln!(
        "fim em {:?}: estado {fim}; cargas {cargas}; var1 {}",
        s.date_ym(),
        company_var1(&s)
    );
    assert_eq!(company_var1(&s), 1, "a regra da inauguração disparou");
    assert!((1..=3).contains(&fim), "terminou com medalha: {fim}");
}

/// Torres de água e areia (melhorias 10 e 11) na estação do tile `t`, se ainda não tiver.
fn torres(s: &mut AppState, t: (i32, i32)) {
    let estacao = id_da_estacao(s, t);
    let (ano, mes) = s.date_ym();
    let mask = s
        .with_game(|save, data, _| bt::improvements(data, save, estacao, ano, mes))
        .unwrap_or_default()
        .iter()
        .filter(|i| matches!(i.row, 10 | 11) && i.available && !i.owned)
        .fold(0u32, |m, i| m | (1 << i.row));
    if mask != 0 {
        let _ = s.issue(BuildCmd::Improve {
            station: estacao,
            mask,
        });
    }
}

/// Id (slot) da estação no tile `t`.
fn id_da_estacao(s: &AppState, t: (i32, i32)) -> i32 {
    let save = game(s).world.save_ref().unwrap();
    save.stations
        .ordered()
        .find(|r| bt::station_tile(save, r.slot as i32) == Some(t))
        .map(|r| r.slot as i32)
        .expect("estação")
}

/// Capítulo 6, ouro: Porto Novo–Volta Grande no início, segundo trem em 1874 e, em 1875, a extensão
/// até Leopoldina e Cataguases (com uma debênture e torres nas estações novas) (D-086, D-088).
#[test]
fn leopoldina_em_etapas_ate_cataguases_termina_com_ouro() {
    let Some(mut s) = state_de("FDB_LEOPOLDINA_MP2", None) else {
        eprintln!("RT2_DIR / FDB_LEOPOLDINA_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("E. F. Leopoldina");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let (px, py) = place(&s, "Porto Novo do Cunha");
    let porto_novo = station_near(&mut s, px + 2, py - 1);
    let volta_grande = estacao_na_borda(&mut s, "Volta Grande");
    assert!(s.show_tool("track", Some(porto_novo), Some(volta_grande)));
    s.apply_tool();
    let ligar = |s: &mut AppState, de: (i32, i32), nome: &str| -> (i32, i32) {
        let e = estacao_na_borda(s, nome);
        let antes = caixa(s);
        assert!(s.show_tool("track", Some(de), Some(e)));
        let plano = game(s).build.plan.clone().expect("plano");
        assert!(plano.error.is_none(), "{nome}: {:?}", plano.error);
        s.apply_tool();
        eprintln!(
            "trilho até {nome}: {:.0}; caixa {:.0}",
            antes - caixa(s),
            caixa(s)
        );
        e
    };
    let mut segundo = false;
    let mut estendido = false;
    let (cargas, fim) = operar_com_um_trem_e(&mut s, co, (1878, 1), |s| {
        if !segundo && s.date_ym() >= (1874, 1) {
            s.open_train_buy();
            assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
            while s.has_dialog() {
                s.close_dialog();
            }
            segundo = true;
        }
        if !estendido && s.date_ym() >= (1875, 1) {
            s.fin_act(super::dialogs::fin::FinAct::Bond, co);
            let _ = s.fin_activated(super::dialogs::fin::A_FIN_OK);
            while s.has_dialog() {
                s.close_dialog();
            }
            let leopoldina = ligar(s, volta_grande, "Leopoldina");
            let cataguases = ligar(s, leopoldina, "Cataguases");
            torres(s, leopoldina);
            torres(s, cataguases);
            estendido = true;
        }
    });
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert!(estendido, "a extensão foi construída");
    assert_eq!(fim, 3, "terminou com ouro");
}

/// Capítulo 7 ("Trilhos no território Kaingang", `FDB_NOROESTE_MP2`): estação em Bauru junto aos
/// armazéns do entroncamento e em Lins junto à lavoura; trilho e um trem até o fim de 1910
/// (D-093, D-099).
#[test]
fn noroeste_bauru_lins_com_trem_termina_com_medalha() {
    let Some(mut s) = state_de("FDB_NOROESTE_MP2", None) else {
        eprintln!("RT2_DIR / FDB_NOROESTE_MP2 missing; skipping");
        return;
    };
    assert_eq!(s.date_ym().0, 1905, "o capítulo começa em 1905");
    s.found_with_defaults("Noroeste do Brasil");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let capital = caixa(&s);
    let (bx, by) = place(&s, "Bauru");
    let bauru = station_near(&mut s, bx + 2, by + 1);
    let lins = estacao_na_borda(&mut s, "Lins");
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(bauru), Some(lins)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "{:?}", plano.error);
    s.apply_tool();
    eprintln!(
        "capital {capital:.0}; estações {:.0}; trilho {:.0}; sobra {:.0}",
        capital - apos_estacoes,
        apos_estacoes - caixa(&s),
        caixa(&s)
    );
    for e in oferta_das_estacoes(&s) {
        eprintln!("{e}");
    }
    let (cargas, fim) = operar_com_um_trem(&mut s, co, (1911, 1));
    eprintln!(
        "fim em {:?}: estado {fim}; cargas {cargas}; var1 {}",
        s.date_ym(),
        company_var1(&s)
    );
    assert_eq!(company_var1(&s), 1, "a regra do prazo disparou");
    assert!((1..=3).contains(&fim), "terminou com medalha: {fim}");
}

/// Capítulo 7, ouro: Bauru–Lins no início, segundo trem em 1906 e, em 1907, a extensão por
/// Penápolis até Araçatuba (com uma debênture e torres nas estações novas): 15 cargas (D-093, D-099).
#[test]
fn noroeste_em_etapas_ate_aracatuba_termina_com_ouro() {
    let Some(mut s) = state_de("FDB_NOROESTE_MP2", None) else {
        eprintln!("RT2_DIR / FDB_NOROESTE_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Noroeste do Brasil");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let (bx, by) = place(&s, "Bauru");
    let bauru = station_near(&mut s, bx + 2, by + 1);
    let lins = estacao_na_borda(&mut s, "Lins");
    assert!(s.show_tool("track", Some(bauru), Some(lins)));
    s.apply_tool();
    let ligar = |s: &mut AppState, de: (i32, i32), nome: &str| -> (i32, i32) {
        let e = estacao_na_borda(s, nome);
        let antes = caixa(s);
        assert!(s.show_tool("track", Some(de), Some(e)));
        let plano = game(s).build.plan.clone().expect("plano");
        assert!(plano.error.is_none(), "{nome}: {:?}", plano.error);
        s.apply_tool();
        torres(s, e);
        eprintln!(
            "trilho até {nome}: {:.0}; caixa {:.0}",
            antes - caixa(s),
            caixa(s)
        );
        e
    };
    let mut segundo = false;
    let mut estendido = false;
    let (cargas, fim) = operar_com_um_trem_e(&mut s, co, (1911, 1), |s| {
        if !segundo && s.date_ym() >= (1906, 1) {
            s.open_train_buy();
            assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
            while s.has_dialog() {
                s.close_dialog();
            }
            segundo = true;
        }
        if !estendido && s.date_ym() >= (1907, 1) {
            s.fin_act(super::dialogs::fin::FinAct::Bond, co);
            let _ = s.fin_activated(super::dialogs::fin::A_FIN_OK);
            while s.has_dialog() {
                s.close_dialog();
            }
            let penapolis = ligar(s, lins, "Penápolis");
            ligar(s, penapolis, "Araçatuba");
            estendido = true;
        }
    });
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert!(estendido, "a extensão foi construída");
    assert_eq!(fim, 3, "terminou com ouro");
}

/// Capítulo 8 ("A ferrovia do Madeira", `FDB_MADEIRA_MP2`): estação em Porto Velho junto aos
/// armazéns da borracha e em Jaci-Paraná junto ao seringal; trilho e um trem até o fim de 1912
/// (D-104, D-109).
#[test]
fn madeira_porto_velho_jaci_com_trem_termina_com_medalha() {
    let Some(mut s) = state_de("FDB_MADEIRA_MP2", None) else {
        eprintln!("RT2_DIR / FDB_MADEIRA_MP2 missing; skipping");
        return;
    };
    assert_eq!(s.date_ym().0, 1907, "o capítulo começa em 1907");
    s.found_with_defaults("Madeira-Mamoré");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let capital = caixa(&s);
    let (px, py) = place(&s, "Porto Velho");
    let porto_velho = station_near(&mut s, px + 2, py + 1);
    let jaci = estacao_na_borda(&mut s, "Jaci-Paraná");
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(porto_velho), Some(jaci)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "{:?}", plano.error);
    s.apply_tool();
    eprintln!(
        "capital {capital:.0}; estações {:.0}; trilho {:.0}; sobra {:.0}",
        capital - apos_estacoes,
        apos_estacoes - caixa(&s),
        caixa(&s)
    );
    for e in oferta_das_estacoes(&s) {
        eprintln!("{e}");
    }
    let (cargas, fim) = operar_com_um_trem(&mut s, co, (1913, 1));
    eprintln!(
        "fim em {:?}: estado {fim}; cargas {cargas}; var1 {}",
        s.date_ym(),
        company_var1(&s)
    );
    assert_eq!(company_var1(&s), 1, "a regra do prazo disparou");
    assert!((1..=3).contains(&fim), "terminou com medalha: {fim}");
}

/// Capítulo 8, ouro: Porto Velho–Jaci-Paraná no início, segundo trem em 1908 e, em 1909, a
/// extensão até Abunã e, em 1911, por Vila Murtinho até Guajará-Mirim (com debêntures e torres)
/// (D-104, D-109).
#[test]
fn madeira_em_etapas_ate_guajara_termina_com_ouro() {
    let Some(mut s) = state_de("FDB_MADEIRA_MP2", None) else {
        eprintln!("RT2_DIR / FDB_MADEIRA_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Madeira-Mamoré");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let (px, py) = place(&s, "Porto Velho");
    let porto_velho = station_near(&mut s, px + 2, py + 1);
    let jaci = estacao_na_borda(&mut s, "Jaci-Paraná");
    assert!(s.show_tool("track", Some(porto_velho), Some(jaci)));
    s.apply_tool();
    let ligar = |s: &mut AppState, de: (i32, i32), nome: &str| -> (i32, i32) {
        let e = estacao_na_borda(s, nome);
        let antes = caixa(s);
        assert!(s.show_tool("track", Some(de), Some(e)));
        let plano = game(s).build.plan.clone().expect("plano");
        assert!(plano.error.is_none(), "{nome}: {:?}", plano.error);
        s.apply_tool();
        torres(s, e);
        eprintln!(
            "trilho até {nome}: {:.0}; caixa {:.0}",
            antes - caixa(s),
            caixa(s)
        );
        e
    };
    let mut segundo = false;
    let mut abuna = None;
    let mut estendido = false;
    let (cargas, fim) = operar_com_um_trem_e(&mut s, co, (1913, 1), |s| {
        if !segundo && s.date_ym() >= (1908, 1) {
            s.open_train_buy();
            assert!(s.build_dialog_activated(super::build_dialogs::A_TB_OK));
            while s.has_dialog() {
                s.close_dialog();
            }
            segundo = true;
        }
        let debentures = |s: &mut AppState, n: usize| {
            for _ in 0..n {
                s.fin_act(super::dialogs::fin::FinAct::Bond, co);
                let _ = s.fin_activated(super::dialogs::fin::A_FIN_OK);
                while s.has_dialog() {
                    s.close_dialog();
                }
            }
        };
        if abuna.is_none() && s.date_ym() >= (1909, 1) {
            debentures(s, 1);
            abuna = Some(ligar(s, jaci, "Abunã"));
        }
        if !estendido && s.date_ym() >= (1911, 1) {
            debentures(s, 2);
            let murtinho = ligar(s, abuna.unwrap(), "Vila Murtinho");
            ligar(s, murtinho, "Guajará-Mirim");
            estendido = true;
        }
    });
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert!(estendido, "a extensão foi construída");
    assert_eq!(fim, 3, "terminou com ouro");
}

/// Capítulo 9 ("O vale do Rio Doce", `FDB_VITORIA_MP2`): estação junto ao porto, no lado
/// continental da baía de Vitória, e em Colatina junto à fazenda; trilho e um trem até o fim de
/// 1910 (D-116, D-121).
#[test]
fn vitoria_porto_colatina_com_trem_termina_com_medalha() {
    let Some(mut s) = state_de("FDB_VITORIA_MP2", None) else {
        eprintln!("RT2_DIR / FDB_VITORIA_MP2 missing; skipping");
        return;
    };
    assert_eq!(s.date_ym().0, 1903, "o capítulo começa em 1903");
    s.found_with_defaults("Vitória a Minas");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let capital = caixa(&s);
    // O porto fica no tile (119, 142) (forma 87, D-120).
    let porto = station_near(&mut s, 118, 140);
    let colatina = estacao_na_borda(&mut s, "Colatina");
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(porto), Some(colatina)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "{:?}", plano.error);
    s.apply_tool();
    eprintln!(
        "capital {capital:.0}; estações {:.0}; trilho {:.0}; sobra {:.0}",
        capital - apos_estacoes,
        apos_estacoes - caixa(&s),
        caixa(&s)
    );
    for e in oferta_das_estacoes(&s) {
        eprintln!("{e}");
    }
    let (cargas, fim) = operar_com_um_trem(&mut s, co, (1911, 1));
    eprintln!(
        "fim em {:?}: estado {fim}; cargas {cargas}; var1 {}",
        s.date_ym(),
        company_var1(&s)
    );
    assert_eq!(company_var1(&s), 1, "a regra do prazo disparou");
    assert!((1..=3).contains(&fim), "terminou com medalha: {fim}");
}

/// Capítulo 9, ouro: porto–Colatina no início e, em 1905, a extensão até Aimorés (com uma
/// debênture e torres); um segundo trem na via única longa rendeu menos (D-116, D-121).
#[test]
fn vitoria_em_etapas_ate_aimores_termina_com_ouro() {
    let Some(mut s) = state_de("FDB_VITORIA_MP2", None) else {
        eprintln!("RT2_DIR / FDB_VITORIA_MP2 missing; skipping");
        return;
    };
    s.found_with_defaults("Vitória a Minas");
    while s.has_dialog() {
        s.close_dialog();
    }
    let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
    let caixa = |s: &AppState| bt::cash(game(s).world.save_ref().unwrap(), co);
    let porto = station_near(&mut s, 118, 140);
    let colatina = estacao_na_borda(&mut s, "Colatina");
    assert!(s.show_tool("track", Some(porto), Some(colatina)));
    s.apply_tool();
    let mut estendido = false;
    let (cargas, fim) = operar_com_um_trem_e(&mut s, co, (1911, 1), |s| {
        if !estendido && s.date_ym() >= (1905, 1) {
            s.fin_act(super::dialogs::fin::FinAct::Bond, co);
            let _ = s.fin_activated(super::dialogs::fin::A_FIN_OK);
            while s.has_dialog() {
                s.close_dialog();
            }
            let aimores = estacao_na_borda(s, "Aimorés");
            let antes = caixa(s);
            assert!(s.show_tool("track", Some(colatina), Some(aimores)));
            let plano = game(s).build.plan.clone().expect("plano");
            assert!(plano.error.is_none(), "Aimorés: {:?}", plano.error);
            s.apply_tool();
            torres(s, aimores);
            eprintln!(
                "trilho até Aimorés: {:.0}; caixa {:.0}",
                antes - caixa(s),
                caixa(s)
            );
            estendido = true;
        }
    });
    eprintln!("fim em {:?}: estado {fim}; cargas {cargas}", s.date_ym());
    assert!(estendido, "a extensão foi construída");
    assert_eq!(fim, 3, "terminou com ouro");
}

/// Elenco brasileiro (etapa 07, `conteudo/mods/brasil/30-locomotivas.toml`, D-122..D-129): com o
/// pacote de `FDB_MODS`, o capítulo 5 (`FDB_PAULISTA_MP2`), quando o slot 56 entra à venda, lista no diálogo de compra os
/// slots 57 e 56 com os nomes "SPR nº 10" e "Paulista nº 1".
#[cfg(feature = "brasil")]
#[test]
fn elenco_brasileiro_no_dialogo_de_compra() {
    // `FDB_PACOTE_BRASIL` (ou `FDB_MODS`): a suíte do upstream roda sem `FDB_MODS`, porque o pacote
    // renomeia locomotivas que os testes do upstream esperam com o nome original.
    let Some(pacote) = std::env::var_os("FDB_PACOTE_BRASIL")
        .or_else(|| std::env::var_os("FDB_MODS"))
        .map(PathBuf::from)
    else {
        eprintln!("FDB_PACOTE_BRASIL / FDB_MODS missing; skipping");
        return;
    };
    let Some(mut s) = state_de("FDB_PAULISTA_MP2", Some(pacote)) else {
        eprintln!("RT2_DIR / FDB_PAULISTA_MP2 missing; skipping");
        return;
    };
    {
        let data = s.data.as_ref().expect("tabelas carregadas");
        let nomes: Vec<(i32, String)> = [7, 61, 57, 56, 12, 17, 15, 27]
            .into_iter()
            .map(|e| (e, s.engine_name(data, e)))
            .collect();
        eprintln!("nomes: {nomes:?}");
        assert!(nomes.contains(&(56, "Paulista nº 1".to_owned())));
        assert!(nomes.contains(&(17, "EFMM nº 4".to_owned())));
    }
    s.found_with_defaults("Companhia Paulista");
    while s.has_dialog() {
        s.close_dialog();
    }
    let (jx, jy) = place(&s, "Jundiaí");
    let (cx, cy) = place(&s, "Campinas");
    station_near(&mut s, jx + 2, jy + 1);
    station_near(&mut s, cx - 1, cy + 1);
    // O slot 56 tem primeiro ano 1872 na tabela; o motor o põe à venda um pouco depois.
    let oferta = |s: &AppState| -> Vec<i32> {
        let (ano, mes) = s.date_ym();
        s.with_game(|save, data, co| bt::engine_rows(data, save, co, ano, mes))
            .unwrap_or_default()
            .iter()
            .map(|r| r.index)
            .collect()
    };
    while !oferta(&s).contains(&56) && s.date_ym() < (1876, 1) {
        s.advance_days(28);
        while s.has_dialog() {
            s.close_dialog();
        }
    }
    // Mensagens acumuladas viram diálogos em `poll_world`; fecha antes de abrir a compra.
    s.poll_world();
    while s.has_dialog() {
        s.close_dialog();
    }
    eprintln!("à venda em {:?}: {:?}", s.date_ym(), oferta(&s));
    assert!(oferta(&s).contains(&56), "o slot 56 entra à venda até 1876");
    s.open_train_buy();
    assert!(
        matches!(game(&s).dialogs.last(), Some(Dialog::TrainBuy { .. })),
        "o diálogo de compra abriu"
    );
    s.update(0.0);
    let labels: Vec<String> =
        s.ui.draw_order()
            .into_iter()
            .filter_map(|(_, id)| match &s.ui.node(id).kind {
                rt2_ui::Kind::Label { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
    for nome in ["SPR nº 10", "Paulista nº 1"] {
        assert!(
            labels.iter().any(|t| t.contains(nome)),
            "o diálogo mostra {nome}: {labels:?}"
        );
    }
}

// ---- Fechamento das etapas 05 a 08 (ADR 0006): salvar/carregar, determinismo, contas e cargas ----

/// Os 9 capítulos: variável do mapa e a primeira linha de cada um (os mesmos cliques dos testes de
/// prata).
const CAPITULOS: [(&str, &str); 9] = [
    ("FDB_MAUA_MP2", "Mauá"),
    ("FDB_DPII_MP2", "D. Pedro II"),
    ("FDB_RECIFE_MP2", "Recife"),
    ("FDB_SPR_MP2", "São Paulo Railway"),
    ("FDB_PAULISTA_MP2", "Paulista"),
    ("FDB_LEOPOLDINA_MP2", "Leopoldina"),
    ("FDB_NOROESTE_MP2", "Noroeste"),
    ("FDB_MADEIRA_MP2", "Madeira-Mamoré"),
    ("FDB_VITORIA_MP2", "Vitória a Minas"),
];

/// Funda a empresa e constrói a primeira linha do capítulo `var`.
fn primeira_linha(s: &mut AppState, var: &str) {
    s.found_with_defaults("Companhia de teste");
    while s.has_dialog() {
        s.close_dialog();
    }
    let p = |s: &AppState, n: &str| place(s, n);
    let (a, b) = match var {
        "FDB_MAUA_MP2" => {
            let ((mx, my), (fx, fy)) = (p(s, "Mauá"), p(s, "Fragoso"));
            (station_near(s, mx, my + 2), station_near(s, fx - 2, fy + 3))
        }
        "FDB_DPII_MP2" => {
            let ((cx, cy), (qx, qy)) = (p(s, "Corte"), p(s, "Queimados"));
            (station_near(s, cx, cy - 4), station_near(s, qx, qy))
        }
        "FDB_RECIFE_MP2" => {
            let ((px, py), (cx, cy)) = (p(s, "Cinco Pontas"), p(s, "Cabo"));
            (station_near(s, px - 2, py + 8), station_near(s, cx - 4, cy))
        }
        "FDB_SPR_MP2" => {
            let (jx, jy) = p(s, "Jundiaí");
            (station_near(s, 81, 128), station_near(s, jx, jy))
        }
        "FDB_PAULISTA_MP2" => {
            let ((jx, jy), (cx, cy)) = (p(s, "Jundiaí"), p(s, "Campinas"));
            (
                station_near(s, jx + 2, jy + 1),
                station_near(s, cx - 1, cy + 1),
            )
        }
        "FDB_LEOPOLDINA_MP2" => {
            let (px, py) = p(s, "Porto Novo do Cunha");
            (
                station_near(s, px + 2, py - 1),
                estacao_na_borda(s, "Volta Grande"),
            )
        }
        "FDB_NOROESTE_MP2" => {
            let (bx, by) = p(s, "Bauru");
            (station_near(s, bx + 2, by + 1), estacao_na_borda(s, "Lins"))
        }
        "FDB_MADEIRA_MP2" => {
            let (px, py) = p(s, "Porto Velho");
            (
                station_near(s, px + 2, py + 1),
                estacao_na_borda(s, "Jaci-Paraná"),
            )
        }
        _ => (station_near(s, 118, 140), estacao_na_borda(s, "Colatina")),
    };
    assert!(s.show_tool("track", Some(a), Some(b)));
    s.apply_tool();
}

/// O save como o jogo o grava (`write_own_save`): estado, câmera e o trailer das regras.
fn bytes_do_save(s: &AppState) -> Vec<u8> {
    let mut b = s.save_with_camera().expect("save").to_bytes();
    rt2_sim::ruleset::append_save_trailer(&mut b, game(s).world.ruleset());
    b
}

/// Equivalência de estado entre duas partidas (ADR 0006): todas as partes do save, menos o bloco da
/// câmera no cabeçalho (o jogo o regrava a partir da tela) e o número de série dos vagões
/// (`car +0x2b`, `vehicle_serial`): no original e no motor ele só existe em memória, recomeça em 0
/// ao carregar e nada na simulação o lê; e o bit de sombra dos tiles (`tile+6 & 0x20`), só de
/// renderização. Devolve as partes que diferem.
fn diferencas_de_estado(a: &AppState, b: &AppState) -> Vec<String> {
    let (sa, sb) = (
        game(a).world.save_ref().unwrap(),
        game(b).world.save_ref().unwrap(),
    );
    let pool = |p: &rt2_formats::map::Pool, mascara: Option<usize>| -> Vec<(usize, Vec<u8>)> {
        p.ordered()
            .map(|r| {
                let mut d = r.data.clone();
                if let Some(o) = mascara {
                    d[o] = 0;
                    d[o + 1] = 0;
                }
                (r.slot, d)
            })
            .collect()
    };
    let mut dif = Vec::new();
    if sa.state != sb.state {
        dif.push("state".to_string());
    }
    if sa.trailer != sb.trailer {
        dif.push("trailer".to_string());
    }
    if sa.game_time_minutes != sb.game_time_minutes {
        dif.push("minutos".to_string());
    }
    if sa.game_seed != sb.game_seed {
        dif.push("seed".to_string());
    }
    // O bit 0x20 do byte 6 do tile é a sombra uniforme da renderização (`flush_redraw`, só na área
    // marcada para redesenho, que existe só em memória); a simulação não o lê.
    let tiles = |m: &rt2_formats::map::Map| -> Vec<rt2_formats::map::Tile> {
        m.tiles
            .iter()
            .map(|t| {
                let mut t = *t;
                t.flags6 &= !0x20;
                t
            })
            .collect()
    };
    if tiles(&sa.map) != tiles(&sb.map) || sa.map.elevation != sb.map.elevation {
        dif.push("mapa".to_string());
    }
    for (nome, x, y, m) in [
        ("structures", &sa.structures, &sb.structures, None),
        ("stations", &sa.stations, &sb.stations, None),
        ("persons", &sa.persons, &sb.persons, None),
        ("companies", &sa.companies, &sb.companies, None),
        ("vagões", &sa.pool_70, &sb.pool_70, Some(0x2b)),
        ("objects", &sa.objects, &sb.objects, None),
        ("pool_78", &sa.pool_78, &sb.pool_78, None),
        ("pool_58", &sa.pool_58, &sb.pool_58, None),
        ("pool_7c", &sa.pool_7c, &sb.pool_7c, None),
        ("pool_80", &sa.pool_80, &sb.pool_80, None),
        ("track_pieces", &sa.track_pieces, &sb.track_pieces, None),
        ("trains", &sa.trains, &sb.trains, None),
        ("places", &sa.places, &sb.places, None),
        ("territories", &sa.territories, &sb.territories, None),
        ("pool_88", &sa.pool_88, &sb.pool_88, None),
    ] {
        if pool(x, m) != pool(y, m) {
            dif.push(nome.to_string());
        }
    }
    if sa.train_extras != sb.train_extras {
        dif.push("train_extras".to_string());
    }
    if sa.rules != sb.rules {
        dif.push("regras".to_string());
    }
    dif
}

/// Partida dobrada (finance.md 1): a soma das 8 contas da empresa (`+0x4766`, f64) é zero.
fn soma_das_contas(s: &AppState, co: i32) -> f64 {
    let save = game(s).world.save_ref().unwrap();
    let r = bt::rec(&save.companies, co).expect("empresa");
    (0..8).map(|i| r.f64(0x4766 + 8 * i)).sum()
}

/// Cargas: as de toda a vida (`+0x19e`) e a soma das entregues em cada território (`+0x480` do
/// bloco do território, i16; scenarios.md 53).
fn cargas_vida_e_por_territorio(s: &AppState, co: i32) -> (i32, i32) {
    let save = game(s).world.save_ref().unwrap();
    let r = bt::rec(&save.companies, co).expect("empresa");
    // Ids de território a partir de 1 (slots do pool); o bloco do id `t` fica em `+0x479 + t*0x1ed`.
    let por_territorio = save
        .territories
        .ordered()
        .map(|t| i32::from(r.i16(0x480 + 0x1ed * t.slot)))
        .sum();
    (r.i32(COMPANY_LOADS), por_territorio)
}

/// Fechamento das etapas 05 a 08 (ADR 0006) nos 9 capítulos:
/// - determinismo: duas partidas idênticas (mesmas ações, mesma seed do mapa) dão o mesmo save,
///   byte a byte, depois de 3 anos com um trem;
/// - salvar e carregar: o estado carregado é equivalente ao salvo (a igualdade binária do save
///   regravado é registrada: difere só quando um bit de sombra de renderização é recalculado);
/// - continuação: duas cargas do mesmo save, um ano depois, continuam equivalentes
///   (`diferencas_de_estado`: tudo menos a câmera e o número de série dos vagões). A sessão
///   original diverge da carregada porque o .GAM não grava o gerador aleatório (rng.md), como
///   no jogo original; isso é só registrado;
/// - contas: a partida dobrada fecha (soma das contas ≈ 0) nos dois momentos;
/// - cargas: as de toda a vida batem com a soma por território.
#[test]
fn fdb_fechamento_salvar_carregar_determinismo_e_contas() {
    let pasta = std::env::temp_dir().join(format!("fdb-fechamento-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let mut rodados = 0;
    for (var, nome) in CAPITULOS {
        let partida = || -> Option<(AppState, i32)> {
            let mut s = state_de(var, None)?;
            primeira_linha(&mut s, var);
            let co = bt::human_company(game(&s).world.save_ref().unwrap()).expect("empresa");
            let (ano0, _) = s.date_ym();
            operar_com_um_trem(&mut s, co, (ano0 + 3, 1));
            Some((s, co))
        };
        let Some((mut s1, co)) = partida() else {
            eprintln!("{nome}: {var} missing; skipping");
            continue;
        };
        let (s2, _) = partida().expect("segunda partida");
        let a1 = bytes_do_save(&s1);
        assert_eq!(
            a1,
            bytes_do_save(&s2),
            "{nome}: determinismo (mesmas ações, mesmo save)"
        );

        // Salvar e carregar.
        let caminho = pasta.join(format!("{}.GAM", var.to_lowercase()));
        std::fs::write(&caminho, &a1).unwrap();
        let mut s3 = state_de(var, None).unwrap();
        s3.start(&caminho).unwrap();
        while s3.has_dialog() {
            s3.close_dialog();
        }
        assert_eq!(s3.date_ym(), s1.date_ym(), "{nome}: a data volta igual");
        let recarregado = bytes_do_save(&s3);
        let binario_igual = recarregado == a1;
        let dif_carga = diferencas_de_estado(&s1, &s3);

        // Contas e cargas no momento do save.
        let contas = soma_das_contas(&s1, co);
        let (vida, por_terr) = cargas_vida_e_por_territorio(&s1, co);

        // Continuação: um ano a mais na original (s1) e em duas cargas do mesmo arquivo (s3, s4).
        // O formato .GAM não grava o estado do gerador aleatório do jogo (rng.md, `0x55d2c0`):
        // a carregada segue outra sequência de sorteios que a sessão original, como no jogo
        // original. O que tem de valer é que carregar o mesmo save dá sempre a mesma partida.
        let mut s4 = state_de(var, None).unwrap();
        s4.start(&caminho).unwrap();
        while s4.has_dialog() {
            s4.close_dialog();
        }
        for s in [&mut s1, &mut s3, &mut s4] {
            for _ in 0..12 {
                s.advance_days(28);
                while s.has_dialog() {
                    s.close_dialog();
                }
            }
        }
        let dif = diferencas_de_estado(&s3, &s4);
        let dif_original = diferencas_de_estado(&s1, &s3);
        let contas2 = soma_das_contas(&s3, co);
        let (vida2, por_terr2) = cargas_vida_e_por_territorio(&s3, co);
        eprintln!(
            "{nome}: save {} bytes; binário igual ao carregar {binario_igual}; equivalente ao carregar {}; duas cargas \
             equivalentes {}; diferente da sessão original em {} parte(s); contas {contas:.6} / \
             {contas2:.6}; cargas {vida}={por_terr} / {vida2}={por_terr2}",
            a1.len(),
            dif_carga.is_empty(),
            dif.is_empty(),
            dif_original.len()
        );
        assert!(
            dif_carga.is_empty(),
            "{nome}: o estado carregado é equivalente ao salvo: {dif_carga:?}"
        );
        assert!(
            dif.is_empty(),
            "{nome}: duas cargas do mesmo save continuam equivalentes: {dif:?}"
        );
        assert!(
            contas.abs() < 1e-3 && contas2.abs() < 1e-3,
            "{nome}: partida dobrada"
        );
        assert_eq!(
            (vida, vida2),
            (por_terr, por_terr2),
            "{nome}: cargas por território"
        );
        rodados += 1;
    }
    std::fs::remove_dir_all(&pasta).ok();
    eprintln!("capítulos conferidos: {rodados}");
}
