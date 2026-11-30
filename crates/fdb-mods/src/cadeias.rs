//! Extensão própria do formato de mod: receitas e nomes de indústrias, nomes de cargas.
//!
//! O `ModData` do upstream não tem as receitas (`industry_type_table`, `0x541ae0`, 2 conjuntos ×
//! 53 tipos × 0x90 bytes, `docs/spec/cargo.md` 7.1). As chaves `[[industrias]]` e `[[cargas]]`
//! moram no mesmo arquivo `.toml`; o `apply_mod_toml` do upstream as ignora (o `ModData` não
//! recusa chaves desconhecidas).
//!
//! A receita alterada vai para `GameData::industries`, que a simulação clona e reconstrói a cada
//! ano (`tick.rs` `rebuild_types`), e também para a imagem do executável, que um ponto da
//! chegada de trens ainda lê direto (`trainstep/arrive.rs`, produto do slot em `+5`).

use serde::Deserialize;

use rt2_sim::cargo::{CARGO_COUNT, INDUSTRY_RECORD_SIZE, INDUSTRY_TYPES, IndustryType, NO_CARGO};
use rt2_sim::data::{ADDR_INDUSTRY_TABLE, GameData};

/// Chaves próprias de um arquivo de mod.
#[derive(Debug, Default, Deserialize)]
pub struct Extensao {
    #[serde(default)]
    pub industrias: Vec<Industria>,
    #[serde(default)]
    pub cargas: Vec<Carga>,
}

/// Um tipo de indústria (o mesmo número do tipo de prédio, `0..53`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Industria {
    pub id: usize,
    /// Conjunto de tipos: 0 padrão, 1 expansão; ausente = os dois.
    pub conjunto: Option<usize>,
    /// Nome mostrado (texto LNG do tipo de prédio).
    pub nome: Option<String>,
    #[serde(default)]
    pub saidas: Vec<Saida>,
}

/// Um dos 4 slots de saída da receita. Campo ausente = fica como no jogo.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saida {
    /// Slot `0..4`.
    pub slot: usize,
    /// `[primeiro, último]` ano em que o slot vale.
    pub anos: Option<[i16; 2]>,
    pub modo: Option<Modo>,
    /// Carga produzida.
    pub produto: Option<u8>,
    /// Lotes por ano (primário) ou taxa de conversão.
    pub taxa: Option<f32>,
    /// Até 2 entradas; a lista substitui as duas (as que faltam ficam vazias).
    pub entradas: Option<Vec<Entrada>>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Modo {
    /// Produz por taxa anual (`mode` 1).
    Primario,
    /// Converte as entradas (`mode` 0).
    Conversor,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entrada {
    pub carga: u8,
    /// Unidades por conversão (conversores).
    #[serde(default)]
    pub quantidade: u8,
    /// Limiar de bônus (primários).
    #[serde(default)]
    pub limiar: f32,
    #[serde(default)]
    pub peso: f32,
}

/// Nome de uma carga (tabela LNG `CARGO_TYPES`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Carga {
    pub id: usize,
    pub nome: String,
}

/// Texto LNG do nome do tipo de prédio `ty` (regra do editor, `editor_ui.rs`): `920 + ty`, ou
/// `3010 + ty - 38` para os tipos da expansão.
pub fn id_nome_industria(ty: usize) -> u32 {
    if ty >= 38 {
        3010 + ty as u32 - 38
    } else {
        920 + ty as u32
    }
}

/// Inverso exato de [`IndustryType::from_raw`]: o registro de 0x90 bytes.
pub fn para_bytes(t: &IndustryType) -> [u8; INDUSTRY_RECORD_SIZE] {
    let mut r = [0u8; INDUSTRY_RECORD_SIZE];
    let f = |r: &mut [u8], o: usize, v: f32| r[o..o + 4].copy_from_slice(&v.to_le_bytes());
    for (s, sl) in t.slots.iter().enumerate() {
        let o = s * 0x20;
        r[o..o + 2].copy_from_slice(&sl.year_from.to_le_bytes());
        r[o + 2..o + 4].copy_from_slice(&sl.year_to.to_le_bytes());
        r[o + 4] = sl.mode;
        r[o + 5] = sl.output;
        f(&mut r, o + 6, sl.rate);
        for (k, (c, n, th, ix, w)) in [(0xa, 0xb, 0xc, 0x10, 0x11), (0x15, 0x16, 0x17, 0x1b, 0x1c)]
            .into_iter()
            .enumerate()
        {
            let inp = &sl.inputs[k];
            r[o + c] = inp.cargo;
            r[o + n] = inp.need;
            f(&mut r, o + th, inp.threshold);
            r[o + ix] = inp.index;
            f(&mut r, o + w, inp.weight);
        }
    }
    r[0x80..0x88].copy_from_slice(&t.inputs);
    r[0x88..0x90].copy_from_slice(&t.weights);
    r
}

fn carga_valida(c: u8, onde: &str) -> Result<(), String> {
    if usize::from(c) >= CARGO_COUNT {
        return Err(format!(
            "{onde}: carga {c} fora da tabela (0..{CARGO_COUNT})"
        ));
    }
    Ok(())
}

/// Confere a extensão inteira antes de aplicar qualquer coisa.
pub fn validar(x: &Extensao, d: &GameData) -> Result<(), String> {
    for i in &x.industrias {
        let onde = format!("industrias id {}", i.id);
        if i.id >= INDUSTRY_TYPES {
            return Err(format!("{onde}: fora da tabela (0..{INDUSTRY_TYPES})"));
        }
        if i.conjunto.is_some_and(|c| c >= d.industries.len()) {
            return Err(format!("{onde}: conjunto deve ser 0 ou 1"));
        }
        if i.nome.as_ref().is_some_and(|n| n.trim().is_empty()) {
            return Err(format!("{onde}: nome vazio"));
        }
        for s in &i.saidas {
            if s.slot >= 4 {
                return Err(format!("{onde}: slot {} (são 0..4)", s.slot));
            }
            if let Some(p) = s.produto {
                carga_valida(p, &onde)?;
            }
            if s.taxa.is_some_and(|t| !t.is_finite() || t < 0.0) {
                return Err(format!("{onde}: taxa inválida"));
            }
            if s.anos.is_some_and(|[a, b]| a > b) {
                return Err(format!("{onde}: anos invertidos"));
            }
            if let Some(e) = &s.entradas {
                if e.len() > 2 {
                    return Err(format!("{onde}: no máximo 2 entradas por slot"));
                }
                for en in e {
                    carga_valida(en.carga, &onde)?;
                    if !en.limiar.is_finite() || !en.peso.is_finite() {
                        return Err(format!("{onde}: limiar/peso inválido"));
                    }
                }
            }
        }
    }
    for c in &x.cargas {
        if c.id >= CARGO_COUNT {
            return Err(format!(
                "cargas: id {} fora da tabela (0..{CARGO_COUNT})",
                c.id
            ));
        }
        if c.nome.trim().is_empty() {
            return Err(format!("cargas: id {} com nome vazio", c.id));
        }
    }
    Ok(())
}

fn aplicar_saida(t: &mut IndustryType, s: &Saida) {
    let sl = &mut t.slots[s.slot];
    if let Some([a, b]) = s.anos {
        sl.year_from = a;
        sl.year_to = b;
    }
    if let Some(m) = s.modo {
        sl.mode = u8::from(m == Modo::Primario);
    }
    if let Some(p) = s.produto {
        sl.output = p;
    }
    if let Some(v) = s.taxa {
        sl.rate = v;
    }
    if let Some(e) = &s.entradas {
        for k in 0..2 {
            let inp = &mut sl.inputs[k];
            match e.get(k) {
                Some(en) => {
                    inp.cargo = en.carga;
                    inp.need = en.quantidade;
                    inp.threshold = en.limiar;
                    inp.weight = en.peso;
                }
                None => {
                    inp.cargo = NO_CARGO;
                    inp.need = 0;
                    inp.threshold = 0.0;
                    inp.weight = 0.0;
                }
            }
            inp.index = 0;
        }
    }
}

/// Nomes a sobrepor: textos LNG por id e entradas de tabela LNG.
#[derive(Debug, Default, PartialEq)]
pub struct Nomes {
    pub textos: Vec<(u32, String)>,
    pub tabelas: Vec<(String, u32, String)>,
}

/// Aplica a extensão (já validada) e devolve os nomes.
pub fn aplicar(x: &Extensao, d: &mut GameData) -> Nomes {
    let mut nomes = Nomes::default();
    for i in &x.industrias {
        let conjuntos = match i.conjunto {
            Some(c) => c..c + 1,
            None => 0..d.industries.len(),
        };
        for c in conjuntos {
            let t = &mut d.industries[c][i.id];
            for s in &i.saidas {
                aplicar_saida(t, s);
            }
            let va =
                ADDR_INDUSTRY_TABLE + ((c * INDUSTRY_TYPES + i.id) * INDUSTRY_RECORD_SIZE) as u32;
            d.image.write_bytes(va, &para_bytes(t));
        }
        if let Some(n) = &i.nome {
            nomes
                .textos
                .push((id_nome_industria(i.id), n.trim().to_owned()));
        }
    }
    for c in &x.cargas {
        nomes.tabelas.push((
            "CARGO_TYPES".to_owned(),
            c.id as u32,
            c.nome.trim().to_owned(),
        ));
    }
    nomes
}
