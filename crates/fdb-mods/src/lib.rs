//! Ferrovias do Brasil — liga o mecanismo de mods do `rt2-sim` (`mods.rs`) ao jogo.
//!
//! Um pacote é uma pasta de arquivos `.toml` no formato de [`ModData`], aplicados em ordem
//! alfabética sobre as tabelas lidas do executável. O que este crate acrescenta ao
//! `apply_mod_toml` do upstream:
//!
//! - **validação**: um id fora da tabela é erro (o upstream o ignora em silêncio), conferido
//!   antes de aplicar, para que um erro de digitação no conteúdo não passe despercebido;
//! - **nomes de locomotiva**: o campo `name` de `[[engines]]` (exportado pelo upstream, mas
//!   ignorado na aplicação) vira uma sobreposição do texto LNG do nome;
//! - **cadeias produtivas** ([`cadeias`]): `[[industrias]]` altera receitas e nomes dos tipos de
//!   indústria, `[[cargas]]` os nomes das cargas.
//!
//! Só altera entradas existentes (66 locomotivas, 175 vagões, 46 cargas, 53 indústrias).
//! Entradas novas além dos slots fixos ficam para a G4 (ADR 0009 do projeto).

pub mod cadeias;

use std::path::{Path, PathBuf};

use rt2_sim::data::GameData;
use rt2_sim::editor_opts::engine_name_id;
use rt2_sim::mods::ModData;

pub use cadeias::Nomes;

/// O que um pacote aplicou.
#[derive(Debug, Default, PartialEq)]
pub struct Aplicado {
    /// Arquivos `.toml` aplicados, na ordem.
    pub arquivos: Vec<PathBuf>,
    /// `(id LNG, texto)`: textos a mostrar no lugar dos do jogo (locomotivas, indústrias).
    pub nomes: Vec<(u32, String)>,
    /// `(tabela LNG, índice, texto)`: entradas de tabela trocadas (cargas).
    pub tabelas: Vec<(String, u32, String)>,
}

/// Confere os ids de um mod contra os tamanhos das tabelas.
fn validar(m: &ModData, d: &GameData) -> Result<(), String> {
    let fora = |tabela: &str, id: usize, n: usize| {
        Err(format!("{tabela}: id {id} fora da tabela (0..{n})"))
    };
    for e in &m.engines {
        if e.id >= d.engines.len() {
            return fora("engines", e.id, d.engines.len());
        }
        if let Some(n) = &e.name
            && n.trim().is_empty()
        {
            return Err(format!("engines: id {} com nome vazio", e.id));
        }
    }
    for v in &m.vehicles {
        if v.id >= d.vehicles.len() {
            return fora("vehicles", v.id, d.vehicles.len());
        }
    }
    for c in &m.cargo {
        if c.id >= d.cargo.len() {
            return fora("cargo", c.id, d.cargo.len());
        }
    }
    for b in &m.buildings {
        if b.id >= d.growth.types.len() {
            return fora("buildings", b.id, d.growth.types.len());
        }
    }
    for e in &m.effects {
        if e.id >= d.scenario_effects.rows.len() {
            return fora("effects", e.id, d.scenario_effects.rows.len());
        }
    }
    Ok(())
}

/// Aplica um mod (texto TOML) e devolve os nomes que ele define. Tudo é validado antes de
/// qualquer mudança.
pub fn aplicar_toml(data: &mut GameData, texto: &str) -> Result<Nomes, String> {
    let m: ModData = toml::from_str(texto).map_err(|e| e.to_string())?;
    let x: cadeias::Extensao = toml::from_str(texto).map_err(|e| e.to_string())?;
    validar(&m, data)?;
    cadeias::validar(&x, data)?;
    data.apply_mod_toml(texto)?;
    let mut nomes = cadeias::aplicar(&x, data);
    nomes.textos.splice(
        0..0,
        m.engines.iter().filter_map(|e| {
            let nome = e.name.as_ref()?.trim().to_owned();
            Some((engine_name_id(&data.image, e.id), nome))
        }),
    );
    Ok(nomes)
}

/// Aplica todos os `.toml` de `pasta` em ordem alfabética. Um nome definido de novo por um
/// arquivo posterior substitui o anterior.
pub fn aplicar_pasta(data: &mut GameData, pasta: &Path) -> Result<Aplicado, String> {
    if !pasta.is_dir() {
        return Err(format!("'{}' não é uma pasta", pasta.display()));
    }
    let mut arquivos: Vec<PathBuf> = std::fs::read_dir(pasta)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    arquivos.sort();
    let mut out = Aplicado::default();
    for p in arquivos {
        let texto = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let n = aplicar_toml(data, &texto).map_err(|e| format!("{}: {e}", p.display()))?;
        for (id, nome) in n.textos {
            out.nomes.retain(|(i, _)| *i != id);
            out.nomes.push((id, nome));
        }
        for (t, i, nome) in n.tabelas {
            out.tabelas.retain(|(tt, ii, _)| !(*tt == t && *ii == i));
            out.tabelas.push((t, i, nome));
        }
        out.arquivos.push(p);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rt2_sim::exe::Exe;

    /// Tabelas do jogo; `None` (encerrado cedo) sem `RT2_DIR`.
    fn dados() -> Option<GameData> {
        let dir = PathBuf::from(std::env::var_os("RT2_DIR")?);
        let exe = Exe::from_bytes(std::fs::read(dir.join("RT2_PLAT.EXE")).ok()?).ok()?;
        GameData::load(&exe).ok()
    }

    #[test]
    fn toml_invalido_e_erro() {
        let m: Result<ModData, _> = toml::from_str("[[engines]]\nid = \"quatro\"");
        assert!(m.is_err());
    }

    #[test]
    fn nome_e_parametros_da_locomotiva() {
        let Some(mut d) = dados() else {
            eprintln!("skipping: sem RT2_DIR");
            return;
        };
        let id_nome = engine_name_id(&d.image, 4);
        let antes = d.engines[4];
        let nomes = aplicar_toml(
            &mut d,
            "[[engines]]\nid = 4\nname = \" Baroneza \"\nfirst_year = 1852\n",
        )
        .unwrap();
        assert_eq!(nomes.textos, vec![(id_nome, "Baroneza".to_owned())]);
        assert_eq!(d.engines[4].first_year, 1852);
        assert_eq!(
            d.engines[4].price, antes.price,
            "o que o mod não diz fica igual"
        );
        assert_eq!(d.engines[4].top_mph, antes.top_mph);
    }

    #[test]
    fn id_fora_da_tabela_e_erro_e_nada_muda() {
        let Some(mut d) = dados() else {
            eprintln!("skipping: sem RT2_DIR");
            return;
        };
        let antes = d.engines[0].first_year;
        let e = aplicar_toml(
            &mut d,
            "[[engines]]\nid = 0\nfirst_year = 1700\n[[engines]]\nid = 66\n",
        );
        assert!(e.unwrap_err().contains("id 66"));
        assert_eq!(d.engines[0].first_year, antes, "validação antes de aplicar");
        let e = aplicar_toml(&mut d, "[[cargo]]\nid = 99\nprice = 1\n");
        assert!(e.is_err());
    }

    #[test]
    fn pasta_aplica_em_ordem_e_o_ultimo_nome_vale() {
        let Some(mut d) = dados() else {
            eprintln!("skipping: sem RT2_DIR");
            return;
        };
        let pasta = std::env::temp_dir().join(format!("fdb-mods-teste-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join("01.toml"), "[[engines]]\nid = 4\nname = \"A\"\n").unwrap();
        std::fs::write(pasta.join("02.toml"), "[[engines]]\nid = 4\nname = \"B\"\n").unwrap();
        std::fs::write(pasta.join("leia.txt"), "ignorado").unwrap();
        let r = aplicar_pasta(&mut d, &pasta).unwrap();
        std::fs::remove_dir_all(&pasta).ok();
        assert_eq!(r.arquivos.len(), 2);
        assert_eq!(r.nomes.len(), 1);
        assert_eq!(r.nomes[0].1, "B");
    }

    #[test]
    fn pasta_inexistente_e_erro() {
        let Some(mut d) = dados() else {
            eprintln!("skipping: sem RT2_DIR");
            return;
        };
        assert!(aplicar_pasta(&mut d, Path::new("nao-existe-fdb")).is_err());
    }

    /// O pacote do projeto (`FDB_PACOTE_BRASIL` ou `FDB_MODS`, ex.: `conteudo/mods/brasil`) aplica sem
    /// erro; encerrado cedo sem `RT2_DIR` ou sem a pasta.
    #[test]
    fn pacote_de_fdb_mods_aplica() {
        let (Some(mut d), Some(pasta)) = (
            dados(),
            std::env::var_os("FDB_PACOTE_BRASIL").or_else(|| std::env::var_os("FDB_MODS")),
        ) else {
            eprintln!("skipping: sem RT2_DIR ou FDB_PACOTE_BRASIL / FDB_MODS");
            return;
        };
        let r = aplicar_pasta(&mut d, Path::new(&pasta)).unwrap();
        assert!(!r.arquivos.is_empty(), "pacote vazio");
        eprintln!(
            "pacote: {} arquivo(s), nomes {:?}",
            r.arquivos.len(),
            r.nomes
        );
    }

    // ---- cadeias produtivas ----------------------------------------------------------------

    fn exe() -> Option<Exe> {
        let dir = PathBuf::from(std::env::var_os("RT2_DIR")?);
        Exe::from_bytes(std::fs::read(dir.join("RT2_PLAT.EXE")).ok()?).ok()
    }

    /// `para_bytes` é o inverso exato de `from_raw` nos 2 × 53 registros do jogo: gravar a
    /// receita de volta na imagem não perde nenhum byte.
    #[test]
    fn registro_de_industria_volta_byte_a_byte() {
        let (Some(exe), Some(d)) = (exe(), dados()) else {
            eprintln!("skipping: sem RT2_DIR");
            return;
        };
        use rt2_sim::cargo::{INDUSTRY_RECORD_SIZE, INDUSTRY_TYPES};
        let mut n = 0;
        for (c, conjunto) in d.industries.iter().enumerate() {
            for (t, tipo) in conjunto.iter().enumerate() {
                let va = rt2_sim::data::ADDR_INDUSTRY_TABLE
                    + ((c * INDUSTRY_TYPES + t) * INDUSTRY_RECORD_SIZE) as u32;
                let bruto = exe.read(va, INDUSTRY_RECORD_SIZE).unwrap();
                assert_eq!(
                    &cadeias::para_bytes(tipo)[..],
                    bruto,
                    "conjunto {c} tipo {t}"
                );
                n += 1;
            }
        }
        assert_eq!(n, 2 * INDUSTRY_TYPES);
    }

    const RECEITA: &str = r#"
[[industrias]]
id = 33
nome = "Engenho"
[[industrias.saidas]]
slot = 0
produto = 21
taxa = 3.5
anos = [1800, 1900]

[[cargas]]
id = 23
nome = "Açúcar mascavo"
"#;

    #[test]
    fn receita_e_nomes_da_industria() {
        let Some(mut d) = dados() else {
            eprintln!("skipping: sem RT2_DIR");
            return;
        };
        let antes = d.industries[0][33].clone();
        let n = aplicar_toml(&mut d, RECEITA).unwrap();
        assert_eq!(n.textos, vec![(953, "Engenho".to_owned())]);
        assert_eq!(
            n.tabelas,
            vec![("CARGO_TYPES".to_owned(), 23, "Açúcar mascavo".to_owned())]
        );
        for c in 0..d.industries.len() {
            let s = &d.industries[c][33].slots[0];
            assert_eq!(
                (s.output, s.rate, s.year_from, s.year_to),
                (21, 3.5, 1800, 1900)
            );
            // o ponto da chegada de trens que lê a imagem enxerga o produto novo
            let va = rt2_sim::data::ADDR_INDUSTRY_TABLE + ((c * 53 + 33) * 0x90) as u32;
            assert_eq!(d.image.u8(va + 5), 21);
        }
        let depois = &d.industries[0][33];
        assert_eq!(
            depois.slots[0].mode, antes.slots[0].mode,
            "modo não dito fica"
        );
        assert_eq!(
            depois.slots[0].inputs, antes.slots[0].inputs,
            "entradas não ditas ficam"
        );
        assert_eq!(depois.slots[1..], antes.slots[1..], "outros slots ficam");
    }

    #[test]
    fn conjunto_unico_e_entradas_substituidas() {
        let Some(mut d) = dados() else {
            eprintln!("skipping: sem RT2_DIR");
            return;
        };
        let outro = d.industries[0][33].clone();
        aplicar_toml(
            &mut d,
            "[[industrias]]\nid = 33\nconjunto = 1\n[[industrias.saidas]]\nslot = 1\nmodo = \"conversor\"\nentradas = [{ carga = 23, quantidade = 2, peso = 1.0 }]\n",
        )
        .unwrap();
        assert_eq!(d.industries[0][33], outro, "o conjunto 0 não muda");
        let s = &d.industries[1][33].slots[1];
        assert_eq!(s.mode, 0);
        assert_eq!((s.inputs[0].cargo, s.inputs[0].need), (23, 2));
        assert_eq!(s.inputs[1].cargo, rt2_sim::cargo::NO_CARGO);
    }

    #[test]
    fn erros_de_receita_nao_mudam_nada() {
        let Some(mut d) = dados() else {
            eprintln!("skipping: sem RT2_DIR");
            return;
        };
        let antes = d.industries.clone();
        let casos = [
            ("[[industrias]]\nid = 53\n", "fora da tabela"),
            (
                "[[industrias]]\nid = 33\n[[industrias.saidas]]\nslot = 4\n",
                "slot 4",
            ),
            (
                "[[industrias]]\nid = 33\n[[industrias.saidas]]\nslot = 0\nproduto = 46\n",
                "carga 46",
            ),
            ("[[industrias]]\nid = 33\nconjunto = 2\n", "conjunto"),
            (
                "[[industrias]]\nid = 33\n[[industrias.saidas]]\nslot = 0\nanos = [1900, 1800]\n",
                "invertidos",
            ),
            (
                "[[industrias]]\nid = 33\n[[industrias.saidas]]\nslot = 0\ntaxa = -1.0\n",
                "taxa",
            ),
            (
                "[[industrias]]\nid = 33\n[[industrias.saidas]]\nslot = 0\nentradas = [{carga=1},{carga=2},{carga=3}]\n",
                "2 entradas",
            ),
            (
                "[[industrias]]\nid = 33\n[[industrias.saidas]]\nslot = 0\nprodutoo = 3\n",
                "produtoo",
            ),
            ("[[cargas]]\nid = 46\nnome = \"x\"\n", "fora da tabela"),
            ("[[cargas]]\nid = 1\nnome = \" \"\n", "vazio"),
            // erro na parte de cadeias impede também a parte do upstream
            (
                "[[engines]]\nid = 4\nfirst_year = 1700\n[[industrias]]\nid = 99\n",
                "fora da tabela",
            ),
        ];
        let ano4 = d.engines[4].first_year;
        for (texto, esperado) in casos {
            let e = aplicar_toml(&mut d, texto).unwrap_err();
            assert!(e.contains(esperado), "{texto:?}: {e}");
        }
        assert_eq!(d.industries, antes);
        assert_eq!(d.engines[4].first_year, ano4);
    }
}
