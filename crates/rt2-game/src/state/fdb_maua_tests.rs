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

/// `[0x573d70]`: 0 em jogo, 1/2/3 vitória bronze/prata/ouro, 4 derrota (scenarios.md §5).
const GAME_OVER: u32 = 0x0057_3d70;
/// `empresa + 0x4219`: CompanyVariable1 (scenarios.md §3.5, token 39).
const COMPANY_VAR1: usize = 0x4219;

fn state() -> Option<AppState> {
    let install = std::env::var_os("RT2_DIR")
        .map(PathBuf::from)
        .filter(|p| p.join("RT2_PLAT.EXE").is_file())?;
    let mapa = std::env::var_os("FDB_MAUA_MP2")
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
    let b = station_near(&mut s, fx, fy);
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
    let b = station_near(&mut s, fx, fy);
    let apos_estacoes = caixa(&s);
    assert!(s.show_tool("track", Some(a), Some(b)));
    let plano = game(&s).build.plan.clone().expect("plano");
    assert!(plano.error.is_none(), "{:?}", plano.error);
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
                "vel {:.1} parado {} trilhos {} cel_mes {} quebrado {} acid {} agua {:.0}",
                f64::from(t.i32(0x69)) / 65536.0,
                t.u8(0x99),
                t.u8(0x9c),
                t.i32(0xe1),
                t.u8(0xed),
                t.u8(0xf2),
                t.f32(0xd7)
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
        if y == 1852 && m <= 6 {
            eprintln!("  {y}-{m}: cargas {} {}", company_loads(&s), posicao(&s).1);
        }
        if y != ano {
            eprintln!(
                "{ano}: cargas {} caixa {:.0} var1 {}",
                company_loads(&s),
                caixa(&s),
                company_var1(&s)
            );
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
