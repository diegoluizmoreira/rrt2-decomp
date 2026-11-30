//! Ferrovias do Brasil (feature `brasil`): a campanha brasileira é o conjunto 2 da tela de
//! campanha, com os capítulos de `FDB_CAMPANHA`; as medalhas vão para um arquivo de progresso
//! próprio (`campaign::FILE_BRASIL`), ao lado do das campanhas do jogo.
//!
//! Precisa de `RT2_DIR` e de `FDB_MAUA_MP2` (mapa gerado, fora do Git); sem eles imprime
//! "skipping" (encerrado cedo, ADR 0006 do projeto).

use std::path::PathBuf;
use std::sync::Arc;

use rt2_render::GameAssets;
use rt2_ui::UiScale;

use super::*;
use crate::campaign::{self, Progress};

fn pasta_temp(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("fdb-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn state(campanha: Option<PathBuf>, saves: PathBuf) -> Option<AppState> {
    let install = std::env::var_os("RT2_DIR")
        .map(PathBuf::from)
        .filter(|p| p.join("RT2_PLAT.EXE").is_file())?;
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
    s.fdb_campanha = campanha;
    s.saves_dir = Some(saves);
    Some(s)
}

fn entradas(s: &AppState) -> Vec<String> {
    match &s.screen {
        Screen::Menu(m) => m
            .entries
            .iter()
            .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect(),
        Screen::Game(_) => panic!("em jogo"),
    }
}

#[test]
fn campanha_brasileira_lista_capitulos_inicia_e_guarda_medalha() {
    let Some(mapa) = std::env::var_os("FDB_MAUA_MP2")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    else {
        eprintln!("skipping: sem FDB_MAUA_MP2");
        return;
    };
    let camp = pasta_temp("campanha");
    let saves = pasta_temp("saves");
    // Capítulos em ordem de nome de arquivo; arquivos de outro tipo são ignorados.
    std::fs::copy(&mapa, camp.join("02-segundo.MP2")).unwrap();
    std::fs::copy(&mapa, camp.join("01-maua-1852.MP2")).unwrap();
    std::fs::write(camp.join("leia.txt"), "x").unwrap();

    let Some(sem) = state(None, saves.clone()) else {
        eprintln!("skipping: sem RT2_DIR");
        return;
    };
    assert_eq!(
        sem.campaign_set_names().len(),
        2,
        "sem FDB_CAMPANHA: as 2 do jogo"
    );
    assert!(
        sem.campaign_list(2).is_empty(),
        "sem FDB_CAMPANHA o conjunto 2 não lista nada"
    );

    let mut s = state(Some(camp.clone()), saves.clone()).unwrap();
    let nomes = s.campaign_set_names();
    assert_eq!(nomes.len(), 3);
    assert_eq!(nomes[2], "Ferrovias do Brasil");
    s.open_page(menus::Page::NewCampaign);
    s.menu_activated(menus::A_CAMP_SET + 2);
    assert_eq!(entradas(&s), vec!["01-maua-1852.MP2", "02-segundo.MP2"]);
    assert_eq!(menus::campaign_text_ids(2, 0), None, "nomes vêm dos mapas");

    s.menu_activated(menus::A_CAMP_PLAY);
    let Screen::Game(g) = &s.screen else {
        panic!("o capítulo 1 não abriu");
    };
    assert_eq!(g.campaign, Some((menus::SET_BRASIL, 0)));
    let ano = g.world.save_ref().unwrap().date.year;
    assert_eq!(ano, 1852, "é o cenário de Mauá");

    s.record_campaign_medal(campaign::SILVER);
    let p = Progress::load(&saves);
    assert_eq!(p.medal(menus::SET_BRASIL, 0), Some(campaign::SILVER));
    assert_eq!(
        p.furthest_unlocked(menus::SET_BRASIL),
        1,
        "capítulo 2 liberado"
    );
    assert_eq!(p.medal(0, 0), None, "não mexe nas campanhas do jogo");
    // A medalha brasileira fica no arquivo próprio; o comum não a contém (a versão sem a feature
    // não a perde ao regravá-lo).
    let texto = std::fs::read_to_string(saves.join(campaign::FILE_BRASIL)).unwrap();
    assert_eq!(
        Progress::parse(&texto),
        p,
        "o arquivo brasileiro volta igual"
    );
    let comum = std::fs::read_to_string(saves.join(campaign::FILE)).unwrap_or_default();
    assert!(
        !comum.contains("2 0 "),
        "o arquivo comum não tem o conjunto 2: {comum:?}"
    );

    std::fs::remove_dir_all(&camp).ok();
    std::fs::remove_dir_all(&saves).ok();
}

#[test]
fn progresso_aceita_o_conjunto_brasileiro_e_recusa_o_quarto() {
    let p = Progress::parse("2 0 3\n2 1 1\n3 0 2\n0 17 1\n");
    assert_eq!(p.medal(2, 0), Some(campaign::GOLD));
    assert_eq!(p.medal(2, 1), Some(campaign::BRONZE));
    assert_eq!(p.medal(3, 0), None);
    assert_eq!(p.medal(0, 17), Some(campaign::BRONZE));
}

/// Cenários regionais (etapa 07): com `FDB_CAMPANHA`, os capítulos também aparecem na lista de
/// cenários avulsos (página New Scenario), no topo da lista; sem ela, a lista é a do jogo.
#[test]
fn capitulos_aparecem_como_cenarios_avulsos() {
    let Some(mapa) = std::env::var_os("FDB_MAUA_MP2")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    else {
        eprintln!("skipping: sem FDB_MAUA_MP2");
        return;
    };
    let camp = pasta_temp("avulsos");
    let saves = pasta_temp("saves-avulsos");
    std::fs::copy(&mapa, camp.join("01-maua-1852.MP2")).unwrap();
    std::fs::copy(&mapa, camp.join("02-segundo.MP2")).unwrap();
    let Some(mut sem) = state(None, saves.clone()) else {
        eprintln!("skipping: sem RT2_DIR");
        return;
    };
    sem.open_page(Page::NewScenario);
    let do_jogo = entradas(&sem);
    let mut com = state(Some(camp.clone()), saves.clone()).unwrap();
    com.open_page(Page::NewScenario);
    let todas = entradas(&com);
    std::fs::remove_dir_all(&camp).ok();
    std::fs::remove_dir_all(&saves).ok();
    assert!(
        !do_jogo.iter().any(|n| n.starts_with("01-maua")),
        "{do_jogo:?}"
    );
    assert_eq!(
        todas.len(),
        do_jogo.len() + 2,
        "os 2 capítulos entram na lista"
    );
    assert_eq!(
        &todas[..2],
        &["01-maua-1852.MP2".to_owned(), "02-segundo.MP2".to_owned()],
        "os capítulos vêm no topo da lista, em ordem"
    );
}
