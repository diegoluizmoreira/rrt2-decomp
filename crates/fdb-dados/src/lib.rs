//! Ferrovias do Brasil — catálogo de dados históricos.
//!
//! O catálogo (`docs/dados/catalogo.md` no repositório do projeto) é uma tabela Markdown com um
//! registro por linha, no formato da skill `registrar-dado-historico`:
//!
//! `| ID | Dado | Valor | Unidade | Ano/período | Região | Tipo | Fonte | Incerteza | Uso no jogo |`
//!
//! Regras verificadas (CLAUDE.md do projeto, "Dados históricos e econômicos"):
//! - ID `D-NNN` único e em ordem crescente;
//! - `Tipo` é `fato`, `estimativa` ou `balanceamento`;
//! - `balanceamento` tem Fonte "design"; `fato`/`estimativa` têm fonte real (não "design");
//! - `estimativa` declara a incerteza; nenhum campo obrigatório fica vazio.
//!
//! Este crate não depende do motor: com a *feature* `brasil` desligada o jogo é o upstream.

use std::collections::BTreeSet;
use std::fmt;

/// Cabeçalho exigido, na ordem.
pub const COLUNAS: [&str; 10] = [
    "ID",
    "Dado",
    "Valor",
    "Unidade",
    "Ano/período",
    "Região",
    "Tipo",
    "Fonte",
    "Incerteza",
    "Uso no jogo",
];

/// Classificação de um dado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    /// Confirmado em fonte confiável.
    Fato,
    /// Derivado ou com fontes divergentes; exige faixa/método em Incerteza.
    Estimativa,
    /// Valor de jogo, sem pretensão histórica (Fonte: "design").
    Balanceamento,
}

impl Tipo {
    fn ler(s: &str) -> Option<Tipo> {
        match s.trim().to_lowercase().as_str() {
            "fato" => Some(Tipo::Fato),
            "estimativa" => Some(Tipo::Estimativa),
            "balanceamento" => Some(Tipo::Balanceamento),
            _ => None,
        }
    }
}

/// Um registro do catálogo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registro {
    /// Número de `D-NNN`.
    pub numero: u32,
    pub dado: String,
    pub valor: String,
    pub unidade: String,
    pub periodo: String,
    pub regiao: String,
    pub tipo: Tipo,
    pub fonte: String,
    pub incerteza: String,
    pub uso: String,
    /// Linha (1-based) no arquivo.
    pub linha: usize,
}

impl Registro {
    /// `D-007` etc.
    pub fn id(&self) -> String {
        format!("D-{:03}", self.numero)
    }
}

/// Um problema encontrado, com a linha do arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problema {
    pub linha: usize,
    pub mensagem: String,
}

impl fmt::Display for Problema {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "linha {}: {}", self.linha, self.mensagem)
    }
}

/// Catálogo lido.
#[derive(Clone, Debug, Default)]
pub struct Catalogo {
    pub registros: Vec<Registro>,
}

impl Catalogo {
    /// IDs presentes (`D-NNN`).
    pub fn ids(&self) -> BTreeSet<String> {
        self.registros.iter().map(Registro::id).collect()
    }

    pub fn get(&self, id: &str) -> Option<&Registro> {
        self.registros.iter().find(|r| r.id() == id)
    }
}

fn celulas(linha: &str) -> Option<Vec<String>> {
    let t = linha.trim();
    if !t.starts_with('|') {
        return None;
    }
    let t = t.strip_prefix('|')?;
    let t = t.strip_suffix('|').unwrap_or(t);
    // `\|` dentro de uma célula é um pipe literal.
    let mut out = Vec::new();
    let mut atual = String::new();
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                atual.push('|');
                chars.next();
            }
            '|' => out.push(std::mem::take(&mut atual).trim().to_owned()),
            _ => atual.push(c),
        }
    }
    out.push(atual.trim().to_owned());
    Some(out)
}

fn separador(cs: &[String]) -> bool {
    cs.iter()
        .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

fn vazio(s: &str) -> bool {
    matches!(s.trim(), "" | "—" | "-" | "–")
}

fn eh_design(fonte: &str) -> bool {
    fonte.trim().to_lowercase().starts_with("design")
}

/// Lê e valida o catálogo. Devolve o catálogo e a lista de problemas (vazia = válido).
/// Só a primeira tabela cujo cabeçalho começa por `ID` é lida; o resto do arquivo é texto livre.
pub fn ler_catalogo(texto: &str) -> (Catalogo, Vec<Problema>) {
    let mut cat = Catalogo::default();
    let mut probs = Vec::new();
    let mut estado = 0u8; // 0 procurando cabeçalho, 1 esperando separador, 2 registros, 3 fim
    let mut anterior: Option<u32> = None;
    let mut vistos = BTreeSet::new();
    for (i, linha) in texto.lines().enumerate() {
        let n = i + 1;
        let Some(cs) = celulas(linha) else {
            if estado == 2 {
                estado = 3;
            }
            continue;
        };
        match estado {
            0 => {
                if cs.first().map(String::as_str) == Some("ID") {
                    if cs != COLUNAS {
                        probs.push(Problema {
                            linha: n,
                            mensagem: format!("cabeçalho deve ser {:?}", COLUNAS),
                        });
                    }
                    estado = 1;
                }
            }
            1 => {
                if !separador(&cs) {
                    probs.push(Problema {
                        linha: n,
                        mensagem: "falta a linha separadora |---| após o cabeçalho".into(),
                    });
                }
                estado = 2;
            }
            2 => {
                let mut p = |m: String| {
                    probs.push(Problema {
                        linha: n,
                        mensagem: m,
                    })
                };
                if cs.len() != COLUNAS.len() {
                    p(format!("{} colunas; esperado {}", cs.len(), COLUNAS.len()));
                    continue;
                }
                let numero = cs[0]
                    .strip_prefix("D-")
                    .filter(|d| d.len() >= 3 && d.chars().all(|c| c.is_ascii_digit()))
                    .and_then(|d| d.parse::<u32>().ok());
                let Some(numero) = numero else {
                    p(format!("ID '{}' fora do formato D-NNN", cs[0]));
                    continue;
                };
                if !vistos.insert(numero) {
                    p(format!("ID D-{numero:03} repetido"));
                }
                if anterior.is_some_and(|a| numero <= a) {
                    p(format!("ID D-{numero:03} fora de ordem"));
                }
                anterior = Some(numero);
                let Some(tipo) = Tipo::ler(&cs[6]) else {
                    p(format!(
                        "Tipo '{}' inválido (fato, estimativa ou balanceamento)",
                        cs[6]
                    ));
                    continue;
                };
                // Um valor de balanceamento pode não ter região ("—").
                let regiao_opcional = tipo == Tipo::Balanceamento;
                for (k, nome) in [
                    (1, "Dado"),
                    (2, "Valor"),
                    (3, "Unidade"),
                    (4, "Ano/período"),
                ]
                .into_iter()
                .chain([(5, "Região"), (7, "Fonte"), (9, "Uso no jogo")])
                {
                    if k == 5 && regiao_opcional {
                        continue;
                    }
                    if vazio(&cs[k]) {
                        p(format!("{nome} vazio"));
                    }
                }
                match tipo {
                    Tipo::Balanceamento if !eh_design(&cs[7]) => {
                        p("balanceamento deve ter Fonte \"design\"".into())
                    }
                    Tipo::Fato | Tipo::Estimativa if eh_design(&cs[7]) => {
                        p("fato/estimativa precisa de fonte real, não \"design\"".into())
                    }
                    _ => {}
                }
                if tipo == Tipo::Estimativa && vazio(&cs[8]) {
                    p("estimativa sem Incerteza (faixa ou método)".into());
                }
                cat.registros.push(Registro {
                    numero,
                    dado: cs[1].clone(),
                    valor: cs[2].clone(),
                    unidade: cs[3].clone(),
                    periodo: cs[4].clone(),
                    regiao: cs[5].clone(),
                    tipo,
                    fonte: cs[7].clone(),
                    incerteza: cs[8].clone(),
                    uso: cs[9].clone(),
                    linha: n,
                });
            }
            _ => {}
        }
    }
    if estado == 0 {
        probs.push(Problema {
            linha: 1,
            mensagem: "tabela do catálogo (cabeçalho começando por ID) não encontrada".into(),
        });
    }
    (cat, probs)
}

/// Referências `D-NNN` num texto qualquer (cenário, regras, briefing), com a linha.
pub fn referencias(texto: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, linha) in texto.lines().enumerate() {
        let b = linha.as_bytes();
        let mut k = 0;
        while k + 2 < b.len() {
            let antes_ok = k == 0 || !b[k - 1].is_ascii_alphanumeric();
            if antes_ok && b[k] == b'D' && b[k + 1] == b'-' {
                let ini = k + 2;
                let mut fim = ini;
                while fim < b.len() && b[fim].is_ascii_digit() {
                    fim += 1;
                }
                if fim - ini >= 3 {
                    out.push((i + 1, linha[k..fim].to_owned()));
                }
                k = fim.max(k + 1);
            } else {
                k += 1;
            }
        }
    }
    out
}

/// Referências de `texto` que não existem no catálogo.
pub fn referencias_quebradas(cat: &Catalogo, texto: &str) -> Vec<Problema> {
    let ids = cat.ids();
    referencias(texto)
        .into_iter()
        .filter(|(_, id)| {
            // Normaliza D-0007 -> D-007.
            let n: u32 = id[2..].parse().unwrap_or(u32::MAX);
            !ids.contains(&format!("D-{n:03}"))
        })
        .map(|(linha, id)| Problema {
            linha,
            mensagem: format!("{id} não existe no catálogo"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAB: &str = "| ID | Dado | Valor | Unidade | Ano/período | Região | Tipo | Fonte | Incerteza | Uso no jogo |\n|---|---|---|---|---|---|---|---|---|---|\n";

    fn cat(linhas: &str) -> (Catalogo, Vec<Problema>) {
        ler_catalogo(&format!("# Catálogo\n\n{CAB}{linhas}"))
    }

    #[test]
    fn um_catalogo_valido_nao_tem_problemas() {
        let (c, p) = cat(concat!(
            "| D-001 | Inauguração | 30/04/1854 | data | 1854 | RJ | fato | IPHAN, https://x | baixa | objetivo |\n",
            "| D-002 | Extensão | 14,5 | km | 1854 | RJ | estimativa | DNIT | 14,5–15 km | mapa |\n",
            "| D-003 | Prêmio ouro | 500 | mil-réis | 1854 | — | balanceamento | design | — | objetivo |\n",
        ));
        assert_eq!(p, vec![]);
        assert_eq!(c.registros.len(), 3);
        assert_eq!(c.registros[1].tipo, Tipo::Estimativa);
        assert_eq!(c.registros[0].linha, 5);
        assert!(c.ids().contains("D-003"));
    }

    #[test]
    fn regras_de_tipo_e_fonte() {
        let (_, p) = cat(concat!(
            "| D-001 | A | 1 | km | 1854 | RJ | balanceamento | livro | — | x |\n",
            "| D-002 | B | 1 | km | 1854 | RJ | fato | design | — | x |\n",
            "| D-003 | C | 1 | km | 1854 | RJ | estimativa | livro | — | x |\n",
            "| D-004 | D | 1 | km | 1854 | RJ | lenda | livro | — | x |\n",
        ));
        let m: Vec<_> = p.iter().map(|x| x.mensagem.as_str()).collect();
        assert!(m[0].contains("balanceamento deve ter Fonte"));
        assert!(m[1].contains("fonte real"));
        assert!(m[2].contains("sem Incerteza"));
        assert!(m[3].contains("Tipo 'lenda'"));
        assert_eq!(p[0].linha, 5);
    }

    #[test]
    fn ids_repetidos_fora_de_ordem_ou_malformados() {
        let (_, p) = cat(concat!(
            "| D-002 | A | 1 | km | 1854 | RJ | fato | f | — | x |\n",
            "| D-001 | A | 1 | km | 1854 | RJ | fato | f | — | x |\n",
            "| D-002 | A | 1 | km | 1854 | RJ | fato | f | — | x |\n",
            "| X-9 | A | 1 | km | 1854 | RJ | fato | f | — | x |\n",
        ));
        let m: Vec<_> = p.iter().map(|x| x.mensagem.as_str()).collect();
        // D-001 após D-002: fora de ordem; o segundo D-002 (maior que D-001): só repetido.
        assert_eq!(m.len(), 3, "{m:?}");
        assert!(m[0].contains("fora de ordem"));
        assert!(m[1].contains("repetido"));
        assert!(m[2].contains("formato D-NNN"));
    }

    #[test]
    fn campos_vazios_e_colunas_erradas() {
        let (_, p) = cat(concat!(
            "| D-001 |  | 1 | km |  | RJ | fato | f | — | x |\n",
            "| D-002 | A | 1 |\n",
        ));
        let m: Vec<_> = p.iter().map(|x| x.mensagem.as_str()).collect();
        assert!(m.contains(&"Dado vazio"));
        assert!(m.contains(&"Ano/período vazio"));
        assert!(m.iter().any(|x| x.contains("3 colunas")));
    }

    #[test]
    fn cabecalho_errado_ou_ausente() {
        let (_, p) = ler_catalogo("| ID | Dado |\n|---|---|\n");
        assert!(p[0].mensagem.contains("cabeçalho deve ser"));
        let (_, p) = ler_catalogo("só texto\n");
        assert!(p[0].mensagem.contains("não encontrada"));
    }

    #[test]
    fn pipe_escapado_fica_na_celula() {
        let (c, p) = cat("| D-001 | A \\| B | 1 | km | 1854 | RJ | fato | f | — | x |\n");
        assert_eq!(p, vec![]);
        assert_eq!(c.registros[0].dado, "A | B");
    }

    #[test]
    fn a_tabela_termina_na_primeira_linha_que_nao_e_tabela() {
        let (c, p) =
            cat("| D-001 | A | 1 | km | 1854 | RJ | fato | f | — | x |\n\n| outra | tabela |\n");
        assert_eq!(p, vec![]);
        assert_eq!(c.registros.len(), 1);
    }

    #[test]
    fn referencias_em_textos_de_cenario() {
        let (c, _) = cat("| D-001 | A | 1 | km | 1854 | RJ | fato | f | — | x |\n");
        let texto = "ano = 1852 # D-001\nmeta = 1 # D-002 e FD-003 não é ref\nD-12 curto";
        assert_eq!(
            referencias(texto),
            vec![(1, "D-001".into()), (2, "D-002".into())]
        );
        let q = referencias_quebradas(&c, texto);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].linha, 2);
        assert!(q[0].mensagem.starts_with("D-002"));
    }
}
