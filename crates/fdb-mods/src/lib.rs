//! Ferrovias do Brasil — liga o mecanismo de mods do `rt2-sim` (`mods.rs`) ao jogo.
//!
//! Um pacote é uma pasta de arquivos `.toml` no formato de [`ModData`], aplicados em ordem
//! alfabética sobre as tabelas lidas do executável. Duas coisas que o `apply_mod_toml` do
//! upstream não faz e este crate acrescenta:
//!
//! - **validação**: um id fora da tabela é erro (o upstream o ignora em silêncio), para que um
//!   erro de digitação no conteúdo não passe despercebido;
//! - **nomes**: o campo `name` de `[[engines]]` (exportado pelo upstream, mas ignorado na
//!   aplicação) vira uma sobreposição do texto LNG do nome da locomotiva, que o jogo mostra.
//!
//! Só altera entradas existentes (66 locomotivas, 175 vagões, 46 cargas...). Tabelas
//! extensíveis ficam para uma etapa seguinte (ADR 0009 do projeto).

use std::path::{Path, PathBuf};

use rt2_sim::data::GameData;
use rt2_sim::editor_opts::engine_name_id;
use rt2_sim::mods::ModData;

/// O que um pacote aplicou.
#[derive(Debug, Default, PartialEq)]
pub struct Aplicado {
    /// Arquivos `.toml` aplicados, na ordem.
    pub arquivos: Vec<PathBuf>,
    /// `(id LNG, texto)`: nomes a mostrar no lugar dos textos do jogo.
    pub nomes: Vec<(u32, String)>,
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

/// Aplica um mod (texto TOML) e devolve os nomes de locomotiva que ele define.
pub fn aplicar_toml(data: &mut GameData, texto: &str) -> Result<Vec<(u32, String)>, String> {
    let m: ModData = toml::from_str(texto).map_err(|e| e.to_string())?;
    validar(&m, data)?;
    data.apply_mod_toml(texto)?;
    Ok(m.engines
        .iter()
        .filter_map(|e| {
            let nome = e.name.as_ref()?.trim().to_owned();
            Some((engine_name_id(&data.image, e.id), nome))
        })
        .collect())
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
        for (id, nome) in aplicar_toml(data, &texto).map_err(|e| format!("{}: {e}", p.display()))? {
            out.nomes.retain(|(i, _)| *i != id);
            out.nomes.push((id, nome));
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
        assert_eq!(nomes, vec![(id_nome, "Baroneza".to_owned())]);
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

    /// O pacote do projeto (`FDB_MODS`, ex.: `conteudo/mods/brasil`) aplica sem erro; encerrado
    /// cedo sem `RT2_DIR` ou sem `FDB_MODS`.
    #[test]
    fn pacote_de_fdb_mods_aplica() {
        let (Some(mut d), Some(pasta)) = (dados(), std::env::var_os("FDB_MODS")) else {
            eprintln!("skipping: sem RT2_DIR ou FDB_MODS");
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
}
