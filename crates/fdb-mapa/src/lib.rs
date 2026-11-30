//! Ferrovias do Brasil — geração de mapas de cenário a partir de relevo real.
//!
//! Pipeline (tudo pela API pública do editor do motor, sem tocar nos crates do upstream):
//! SRTM `.hgt` → reamostragem nos cantos do mapa → imagem PCX de cinza (formato do diálogo
//! *From Image* do editor) → `World::editor_import_image` → pintura de água/mangue/floresta →
//! lugares e territórios → `.MP2`.

use serde::Deserialize;

// ---- receita ---------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct Receita {
    pub mapa: Mapa,
    pub relevo: Relevo,
    pub pintura: Pintura,
    #[serde(default, rename = "lugar")]
    pub lugares: Vec<Lugar>,
    #[serde(default, rename = "territorio")]
    pub territorios: Vec<Territorio>,
    /// Regras, locomotivas, portos e indústrias do cenário (opcional: sem isto, só o mapa).
    pub cenario: Option<Cenario>,
}

#[derive(Debug, Deserialize)]
pub struct Cenario {
    /// Descrição curta (lista de cenários; até 300 bytes Latin-1).
    pub descricao: String,
    /// Índices das locomotivas liberadas (todas as outras ficam bloqueadas).
    pub locomotivas: Vec<usize>,
    /// Caixa pessoal inicial de cada jogador (alimenta o capital da empresa na fundação).
    pub caixa_jogador: Option<f64>,
    /// Cargas a ligar na lista `cargo_enabled` do save (`0x5705d5`, estado `+0xed`, 46 bytes), além
    /// das que o modelo já traz. Um slot de indústria só produz se a carga dele estiver ligada
    /// (`industry_slot_active`); o motor não recalcula a lista a partir do mapa.
    #[serde(default)]
    pub ativar_cargas: Vec<usize>,
    /// Restrições gerais a liberar (índice `i` de `0x5706a9 + i`, 0..21, docs/spec/finance.md 13.9;
    /// ex.: 6 emitir debêntures, 7 resgatá-las). O modelo pode trazer algumas bloqueadas.
    #[serde(default)]
    pub permitir: Vec<usize>,
    #[serde(default, rename = "porto")]
    pub portos: Vec<Porto>,
    #[serde(default, rename = "industria")]
    pub industrias: Vec<Industria>,
    #[serde(default, rename = "regra")]
    pub regras: Vec<RegraReceita>,
}

/// Linha `k` (0..3) da tabela de portos do cenário.
#[derive(Debug, Deserialize)]
pub struct Porto {
    pub linha: usize,
    pub anual: bool,
    pub fornece: Option<u8>,
    pub demanda: Option<u8>,
    pub quantidade: i32,
}

/// Prédio posicionado pelo editor (forma 24..121) perto de uma coordenada (`lat`/`lon`) ou de
/// um lugar da receita (`perto_de`, deslocado `dx`/`dy` tiles) — o segundo modo serve para pôr
/// produtores no raio de captação de uma estação (2 tiles na pequena, `terrain-track.md` 3.3).
#[derive(Debug, Deserialize)]
pub struct Industria {
    pub nome: String,
    pub forma: i32,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    #[serde(default)]
    pub perto_de: Option<String>,
    #[serde(default)]
    pub dx: i32,
    #[serde(default)]
    pub dy: i32,
}

/// Regra do motor em forma de receita. `condicao` aceita `{Nome do lugar}` (vira o id da cidade).
#[derive(Debug, Deserialize)]
pub struct RegraReceita {
    pub titulo: String,
    #[serde(default)]
    pub condicao: String,
    /// 0 início do ano, 1 fim do ano, 2 início do mês, 3 fim do mês, 4 trilho, 5 empresa
    /// criada, 6 briefing, 7 status do briefing (`docs/spec/scenarios.md` §2.2).
    pub gatilho: u8,
    #[serde(default = "verdadeiro")]
    pub uma_vez: bool,
    /// Testar contra cada empresa humana.
    #[serde(default)]
    pub por_empresa: bool,
    /// Restringe ao território com este nome (testa por território).
    pub territorio: Option<String>,
    /// Pares `[efeito, valor]` (1..3 vitória bronze/prata/ouro, 4 derrota, 249 Set
    /// CompanyVariable1...; tabela em `docs/spec/scenarios.md` §4.1).
    #[serde(default)]
    pub efeitos: Vec<[i32; 2]>,
    #[serde(default)]
    pub mensagem: String,
    #[serde(default)]
    pub jornal: bool,
}

fn verdadeiro() -> bool {
    true
}

/// Troca `{Nome}` pelo número dado por `id`; erro se algum nome não existir.
pub fn resolver_condicao(cond: &str, id: impl Fn(&str) -> Option<u16>) -> anyhow::Result<String> {
    let mut out = String::new();
    let mut resto = cond;
    while let Some(i) = resto.find('{') {
        out.push_str(&resto[..i]);
        let fim = resto[i..]
            .find('}')
            .ok_or_else(|| anyhow::anyhow!("'{{' sem '}}' em {cond:?}"))?;
        let nome = &resto[i + 1..i + fim];
        let n = id(nome).ok_or_else(|| anyhow::anyhow!("lugar {nome:?} não existe"))?;
        out.push_str(&n.to_string());
        resto = &resto[i + fim + 1..];
    }
    out.push_str(resto);
    Ok(out)
}

#[derive(Debug, Deserialize)]
pub struct Mapa {
    pub nome: String,
    pub ano_inicial: u16,
    pub norte: f64,
    pub sul: f64,
    pub oeste: f64,
    pub leste: f64,
    pub largura: usize,
    pub altura: usize,
    pub metros_por_unidade: f64,
    pub escala_importacao: i32,
}

#[derive(Debug, Deserialize)]
pub struct Relevo {
    /// Um bloco, com o canto noroeste em `lat_norte`/`lon_oeste`.
    pub arquivo: Option<String>,
    /// Vários blocos vizinhos (mosaico); o canto de cada um vem do nome SRTM.
    #[serde(default)]
    pub arquivos: Vec<String>,
    pub lat_norte: Option<f64>,
    pub lon_oeste: Option<f64>,
    pub amostras: usize,
}

impl Relevo {
    /// `(arquivo, lat_norte, lon_oeste)` de cada bloco a ler.
    pub fn blocos(&self) -> anyhow::Result<Vec<(String, f64, f64)>> {
        match (&self.arquivo, self.arquivos.is_empty()) {
            (Some(a), true) => {
                let canto = match (self.lat_norte, self.lon_oeste) {
                    (Some(la), Some(lo)) => (la, lo),
                    _ => canto_do_bloco(a)?,
                };
                Ok(vec![(a.clone(), canto.0, canto.1)])
            }
            (None, false) => self
                .arquivos
                .iter()
                .map(|a| canto_do_bloco(a).map(|(la, lo)| (a.clone(), la, lo)))
                .collect(),
            _ => anyhow::bail!("[relevo]: use `arquivo` ou `arquivos`, não os dois nem nenhum"),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Pintura {
    pub mangue_ate_m: f64,
    pub mangue_distancia_tiles: i32,
    pub floresta_acima_m: f64,
    pub floresta_rampa_min: f64,
    pub tipo_arvore: u8,
}

#[derive(Debug, Deserialize)]
pub struct Lugar {
    pub nome: String,
    pub tipo: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub nota: String,
    /// Classe de tamanho 0..4 (aldeia .. megalópole) para cidades.
    pub tamanho: Option<u8>,
}

#[derive(Debug, Deserialize)]
pub struct Territorio {
    pub nome: String,
    pub norte: Option<f64>,
    pub sul: Option<f64>,
    pub oeste: Option<f64>,
    pub leste: Option<f64>,
}

impl Receita {
    pub fn ler(texto: &str) -> anyhow::Result<Receita> {
        let r: Receita = toml::from_str(texto)?;
        let m = &r.mapa;
        anyhow::ensure!(m.norte > m.sul && m.leste > m.oeste, "recorte invertido");
        anyhow::ensure!(
            (20..=500).contains(&m.largura) && (20..=500).contains(&m.altura),
            "o editor aceita 20..500 tiles por lado (editor_modals.rs)"
        );
        anyhow::ensure!(
            !m.largura.is_multiple_of(2),
            "largura ímpar: a imagem de alturas (largura + 1) precisa ter largura par"
        );
        anyhow::ensure!((1700..=2100).contains(&m.ano_inicial), "ano 1700..2100");
        anyhow::ensure!(m.metros_por_unidade > 0.0, "metros_por_unidade > 0");
        Ok(r)
    }
}

impl Mapa {
    /// Latitude/longitude do canto `(x, y)` (0..=largura, 0..=altura); y cresce para o sul.
    pub fn canto(&self, x: f64, y: f64) -> (f64, f64) {
        let lat = self.norte - y * (self.norte - self.sul) / self.altura as f64;
        let lon = self.oeste + x * (self.leste - self.oeste) / self.largura as f64;
        (lat, lon)
    }

    /// Tile que contém `(lat, lon)`, se dentro do recorte.
    pub fn tile(&self, lat: f64, lon: f64) -> Option<(i32, i32)> {
        let x = (lon - self.oeste) / (self.leste - self.oeste) * self.largura as f64;
        let y = (self.norte - lat) / (self.norte - self.sul) * self.altura as f64;
        let (x, y) = (x.floor() as i32, y.floor() as i32);
        (x >= 0 && y >= 0 && (x as usize) < self.largura && (y as usize) < self.altura)
            .then_some((x, y))
    }

    /// Lado aproximado do tile em metros (leste-oeste, norte-sul) na latitude média.
    pub fn metros_por_tile(&self) -> (f64, f64) {
        let lat = (self.norte + self.sul) / 2.0;
        let m_grau = 111_320.0;
        (
            (self.leste - self.oeste) * m_grau * lat.to_radians().cos() / self.largura as f64,
            (self.norte - self.sul) * m_grau / self.altura as f64,
        )
    }
}

// ---- relevo SRTM -----------------------------------------------------------------------------

/// Relevo SRTM: um bloco (`.hgt`, `n × n` amostras i16 big-endian, linha 0 = borda norte) ou um
/// mosaico de blocos vizinhos ([`Srtm::mosaico`]), numa grade de `linhas × colunas` amostras com
/// `n − 1` amostras por grau.
pub struct Srtm {
    /// Amostras por lado de um bloco (3601 no SRTM 1″).
    pub n: usize,
    pub lat_norte: f64,
    pub lon_oeste: f64,
    pub linhas: usize,
    pub colunas: usize,
    pub alt: Vec<i16>,
}

/// Valor de vazio do SRTM.
pub const VAZIO: i16 = -32768;

/// Canto noroeste `(lat_norte, lon_oeste)` de um bloco pelo nome SRTM (`S23W044…` cobre
/// −23..−22 de latitude e −44..−43 de longitude).
pub fn canto_do_bloco(nome: &str) -> anyhow::Result<(f64, f64)> {
    let b = nome.as_bytes();
    anyhow::ensure!(
        b.len() >= 7
            && matches!(b[0], b'N' | b'S')
            && matches!(b[3], b'E' | b'W')
            && b[1..3].iter().chain(&b[4..7]).all(u8::is_ascii_digit),
        "nome de bloco SRTM inválido: {nome} (esperado como S23W044.hgt.gz)"
    );
    let lat: f64 = nome[1..3].parse()?;
    let lon: f64 = nome[4..7].parse()?;
    let lat_sul = if b[0] == b'S' { -lat } else { lat };
    let lon_oeste = if b[3] == b'W' { -lon } else { lon };
    Ok((lat_sul + 1.0, lon_oeste))
}

impl Srtm {
    pub fn de_bytes(raw: &[u8], n: usize, lat_norte: f64, lon_oeste: f64) -> anyhow::Result<Srtm> {
        anyhow::ensure!(raw.len() == n * n * 2, "tamanho {} ≠ {n}²·2", raw.len());
        let alt = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_be_bytes(*b))
            .collect();
        Ok(Srtm {
            n,
            lat_norte,
            lon_oeste,
            linhas: n,
            colunas: n,
            alt,
        })
    }

    /// Junta blocos vizinhos de 1° num retângulo. Blocos vizinhos repetem a linha/coluna da
    /// borda comum; a grade final tem `k·(n − 1) + 1` amostras por lado. Todos os blocos do
    /// retângulo precisam estar presentes e ter o mesmo `n`.
    pub fn mosaico(blocos: Vec<Srtm>) -> anyhow::Result<Srtm> {
        anyhow::ensure!(!blocos.is_empty(), "mosaico sem blocos");
        let n = blocos[0].n;
        anyhow::ensure!(
            blocos
                .iter()
                .all(|b| b.n == n && b.linhas == n && b.colunas == n),
            "mosaico: blocos de tamanhos diferentes"
        );
        let norte = blocos.iter().map(|b| b.lat_norte).fold(f64::MIN, f64::max);
        let oeste = blocos.iter().map(|b| b.lon_oeste).fold(f64::MAX, f64::min);
        let sul = blocos
            .iter()
            .map(|b| b.lat_norte - 1.0)
            .fold(f64::MAX, f64::min);
        let leste = blocos
            .iter()
            .map(|b| b.lon_oeste + 1.0)
            .fold(f64::MIN, f64::max);
        let (kl, kc) = (
            (norte - sul).round() as usize,
            (leste - oeste).round() as usize,
        );
        anyhow::ensure!(
            blocos.len() == kl * kc,
            "mosaico: {} bloco(s) para um retângulo de {kl}×{kc}",
            blocos.len()
        );
        let p = n - 1;
        let (linhas, colunas) = (kl * p + 1, kc * p + 1);
        let mut alt = vec![VAZIO; linhas * colunas];
        let mut visto = vec![false; kl * kc];
        for b in &blocos {
            let bl = (norte - b.lat_norte).round() as usize;
            let bc = (b.lon_oeste - oeste).round() as usize;
            anyhow::ensure!(!visto[bl * kc + bc], "mosaico: bloco repetido");
            visto[bl * kc + bc] = true;
            for l in 0..n {
                let dst = (bl * p + l) * colunas + bc * p;
                alt[dst..dst + n].copy_from_slice(&b.alt[l * n..(l + 1) * n]);
            }
        }
        Ok(Srtm {
            n,
            lat_norte: norte,
            lon_oeste: oeste,
            linhas,
            colunas,
            alt,
        })
    }

    fn em(&self, lin: usize, col: usize) -> f64 {
        let v = self.alt[lin.min(self.linhas - 1) * self.colunas + col.min(self.colunas - 1)];
        if v == VAZIO { 0.0 } else { f64::from(v) }
    }

    /// Altitude (m) por interpolação bilinear; fora da grade → erro.
    pub fn altitude(&self, lat: f64, lon: f64) -> anyhow::Result<f64> {
        let passo = 1.0 / (self.n - 1) as f64;
        let lin = (self.lat_norte - lat) / passo;
        let col = (lon - self.lon_oeste) / passo;
        anyhow::ensure!(
            (0.0..=(self.linhas - 1) as f64).contains(&lin)
                && (0.0..=(self.colunas - 1) as f64).contains(&col),
            "({lat}, {lon}) fora do relevo SRTM"
        );
        let (l0, c0) = (lin.floor() as usize, col.floor() as usize);
        let (fl, fc) = (lin - l0 as f64, col - c0 as f64);
        let a = self.em(l0, c0) * (1.0 - fc) + self.em(l0, c0 + 1) * fc;
        let b = self.em(l0 + 1, c0) * (1.0 - fc) + self.em(l0 + 1, c0 + 1) * fc;
        Ok(a * (1.0 - fl) + b * fl)
    }

    /// Média das amostras numa janela de `dlat × dlon` graus centrada em `(lat, lon)` (recortada
    /// à grade). O SRTM é um modelo de *superfície* (copa das árvores, prédios): a média sobre a
    /// área que um canto do mapa representa tira esse ruído, que viraria rampa artificial.
    pub fn altitude_media(&self, lat: f64, lon: f64, dlat: f64, dlon: f64) -> f64 {
        let passo = 1.0 / (self.n - 1) as f64;
        let (ll, lc) = ((self.linhas - 1) as f64, (self.colunas - 1) as f64);
        let l0 = ((self.lat_norte - (lat + dlat / 2.0)) / passo)
            .round()
            .clamp(0.0, ll) as usize;
        let l1 = ((self.lat_norte - (lat - dlat / 2.0)) / passo)
            .round()
            .clamp(0.0, ll) as usize;
        let c0 = ((lon - dlon / 2.0 - self.lon_oeste) / passo)
            .round()
            .clamp(0.0, lc) as usize;
        let c1 = ((lon + dlon / 2.0 - self.lon_oeste) / passo)
            .round()
            .clamp(0.0, lc) as usize;
        let (mut soma, mut n) = (0.0, 0usize);
        for l in l0..=l1 {
            for c in c0..=c1 {
                soma += self.em(l, c);
                n += 1;
            }
        }
        soma / n.max(1) as f64
    }
}

/// Altitudes (m) dos `(largura + 1) × (altura + 1)` cantos do mapa, linha a linha, por amostra
/// pontual (bilinear) — usada para decidir água e costa.
pub fn altitudes_dos_cantos(m: &Mapa, dem: &Srtm) -> anyhow::Result<Vec<f64>> {
    let mut out = Vec::with_capacity((m.largura + 1) * (m.altura + 1));
    for y in 0..=m.altura {
        for x in 0..=m.largura {
            let (lat, lon) = m.canto(x as f64, y as f64);
            out.push(dem.altitude(lat, lon)?);
        }
    }
    Ok(out)
}

/// Altitudes (m) dos cantos como média da área de um tile em volta de cada canto — usada para
/// o relevo (alturas do motor), sem o ruído de copa/prédios do SRTM. Mar fica em ≤ 0 onde a
/// amostra pontual é mar, para a costa não "subir".
pub fn altitudes_medias_dos_cantos(m: &Mapa, dem: &Srtm, ponto: &[f64]) -> Vec<f64> {
    let dlat = (m.norte - m.sul) / m.altura as f64;
    let dlon = (m.leste - m.oeste) / m.largura as f64;
    let mut out = Vec::with_capacity(ponto.len());
    for y in 0..=m.altura {
        for x in 0..=m.largura {
            let (lat, lon) = m.canto(x as f64, y as f64);
            let p = ponto[y * (m.largura + 1) + x];
            out.push(if p <= 0.0 {
                p
            } else {
                dem.altitude_media(lat, lon, dlat, dlon).max(0.5)
            });
        }
    }
    out
}

/// Pixel da imagem de alturas para uma altitude: o importador faz `h = (p − 1) · escala/100`;
/// queremos `h = metros / metros_por_unidade`, e mar (≤ 0 m) abaixo de terra (p = 0).
pub fn pixel(metros: f64, m: &Mapa) -> u8 {
    if metros <= 0.0 {
        return 0;
    }
    let unidades = metros / m.metros_por_unidade;
    let p = 1.0 + unidades * 100.0 / f64::from(m.escala_importacao);
    p.round().clamp(1.0, 255.0) as u8
}

// ---- PCX -------------------------------------------------------------------------------------

/// PCX de 8 bits, 1 plano, paleta de cinza (o que o diálogo *From Image* lê: RLE, marcador
/// `0x0C` e 768 bytes de paleta; luminância = (R+G+B)/3 = o próprio valor).
pub fn pcx_cinza(largura: usize, altura: usize, px: &[u8]) -> Vec<u8> {
    assert_eq!(px.len(), largura * altura);
    assert!(
        largura.is_multiple_of(2),
        "largura par: o leitor usa stride = (xmax + 2) & !1"
    );
    let mut out = vec![0u8; 128];
    out[0] = 10; // fabricante ZSoft
    out[1] = 5; // versão 3.0
    out[2] = 1; // RLE
    out[3] = 8; // bits por pixel
    let put16 =
        |o: &mut Vec<u8>, at: usize, v: u16| o[at..at + 2].copy_from_slice(&v.to_le_bytes());
    put16(&mut out, 8, (largura - 1) as u16); // xmax
    put16(&mut out, 10, (altura - 1) as u16); // ymax
    put16(&mut out, 12, 72);
    put16(&mut out, 14, 72);
    out[65] = 1; // planos
    put16(&mut out, 66, largura as u16); // bytes por linha
    put16(&mut out, 68, 2); // paleta de cinza
    for linha in px.chunks_exact(largura) {
        let mut i = 0;
        while i < linha.len() {
            let v = linha[i];
            let mut n = 1;
            while i + n < linha.len() && linha[i + n] == v && n < 63 {
                n += 1;
            }
            if n > 1 || v >= 0xC0 {
                out.push(0xC0 | n as u8);
            }
            out.push(v);
            i += n;
        }
    }
    out.push(0x0C);
    for v in 0..=255u8 {
        out.extend_from_slice(&[v, v, v]);
    }
    out
}

/// Disponibilidade das locomotivas liberadas num capítulo que começa em `ano`: o motor só vende
/// a locomotiva habilitada entre o primeiro e o último ano dela (`engine_available`,
/// docs/spec/trains.md). `motores[i]` = (habilitada, primeiro ano, último ano).
#[derive(Debug, PartialEq, Eq)]
pub struct Progressao {
    /// Vendidas no início do capítulo.
    pub no_inicio: Vec<usize>,
    /// Chegam depois: (slot, primeiro ano).
    pub chegam: Vec<(usize, u16)>,
    /// Saem de linha depois do início: (slot, último ano).
    pub saem: Vec<(usize, u16)>,
}

pub fn progressao(
    motores: &[(bool, u16, u16)],
    liberadas: &[usize],
    ano: u16,
) -> anyhow::Result<Progressao> {
    let mut p = Progressao {
        no_inicio: Vec::new(),
        chegam: Vec::new(),
        saem: Vec::new(),
    };
    for &i in liberadas {
        let Some(&(on, ini, fim)) = motores.get(i) else {
            anyhow::bail!("locomotiva {i} fora da tabela (0..{})", motores.len());
        };
        anyhow::ensure!(on, "locomotiva {i} desabilitada no jogo: nunca é vendida");
        anyhow::ensure!(
            fim >= ano,
            "locomotiva {i} saiu de linha em {fim}, antes de {ano}"
        );
        if ini <= ano {
            p.no_inicio.push(i);
        } else {
            p.chegam.push((i, ini));
        }
        if fim > ano {
            p.saem.push((i, fim));
        }
    }
    anyhow::ensure!(
        !p.no_inicio.is_empty(),
        "nenhuma locomotiva liberada é vendida em {ano}"
    );
    p.chegam.sort_by_key(|&(_, a)| a);
    p.saem.sort_by_key(|&(_, a)| a);
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapa() -> Mapa {
        Mapa {
            nome: "t".into(),
            ano_inicial: 1852,
            norte: -22.0,
            sul: -23.0,
            oeste: -44.0,
            leste: -43.0,
            largura: 99,
            altura: 100,
            metros_por_unidade: 2.0,
            escala_importacao: 200,
        }
    }

    #[test]
    fn cantos_e_tiles_vao_do_noroeste_ao_sudeste() {
        let m = mapa();
        assert_eq!(m.canto(0.0, 0.0), (-22.0, -44.0));
        assert_eq!(m.canto(99.0, 100.0), (-23.0, -43.0));
        assert_eq!(m.tile(-22.001, -43.999), Some((0, 0)));
        assert_eq!(m.tile(-22.999, -43.001), Some((98, 99)));
        assert_eq!(m.tile(-21.9, -43.5), None);
        let (ex, ny) = m.metros_por_tile();
        assert!((ny - 1113.2).abs() < 1.0 && ex < ny);
    }

    #[test]
    fn srtm_interpola_e_trata_vazio() {
        // 3x3: linha norte 0,10,20; meio 0,VAZIO,0; sul 30,30,30.
        let v: [i16; 9] = [0, 10, 20, 0, VAZIO, 0, 30, 30, 30];
        let raw: Vec<u8> = v.iter().flat_map(|x| x.to_be_bytes()).collect();
        let d = Srtm::de_bytes(&raw, 3, -22.0, -44.0).unwrap();
        assert_eq!(d.altitude(-22.0, -44.0).unwrap(), 0.0);
        assert_eq!(d.altitude(-22.0, -43.5).unwrap(), 10.0);
        assert_eq!(d.altitude(-22.0, -43.75).unwrap(), 5.0);
        assert_eq!(d.altitude(-22.5, -43.5).unwrap(), 0.0); // vazio = 0
        assert_eq!(d.altitude(-23.0, -43.0).unwrap(), 30.0);
        assert!(d.altitude(-23.1, -43.0).is_err());
        assert!(Srtm::de_bytes(&raw[..10], 3, 0.0, 0.0).is_err());
    }

    #[test]
    fn canto_do_bloco_pelo_nome() {
        assert_eq!(canto_do_bloco("S23W044.hgt.gz").unwrap(), (-22.0, -44.0));
        assert_eq!(canto_do_bloco("S09W035.hgt.gz").unwrap(), (-8.0, -35.0));
        assert_eq!(canto_do_bloco("N01E010.hgt").unwrap(), (2.0, 10.0));
        assert!(canto_do_bloco("bloco.hgt").is_err());
    }

    /// Bloco 3×3 com todas as amostras iguais a `v`.
    fn bloco(v: i16, lat_norte: f64, lon_oeste: f64) -> Srtm {
        let raw: Vec<u8> = std::iter::repeat_n(v.to_be_bytes(), 9).flatten().collect();
        Srtm::de_bytes(&raw, 3, lat_norte, lon_oeste).unwrap()
    }

    #[test]
    fn mosaico_junta_blocos_vizinhos() {
        // 2×2 blocos de 1°: noroeste 10, nordeste 20, sudoeste 30, sudeste 40.
        let d = Srtm::mosaico(vec![
            bloco(40, -8.0, -35.0),
            bloco(10, -7.0, -36.0),
            bloco(30, -8.0, -36.0),
            bloco(20, -7.0, -35.0),
        ])
        .unwrap();
        assert_eq!((d.linhas, d.colunas), (5, 5));
        assert_eq!((d.lat_norte, d.lon_oeste), (-7.0, -36.0));
        assert_eq!(d.altitude(-7.25, -35.75).unwrap(), 10.0);
        assert_eq!(d.altitude(-7.25, -34.25).unwrap(), 20.0);
        assert_eq!(d.altitude(-8.75, -35.75).unwrap(), 30.0);
        assert_eq!(d.altitude(-8.75, -34.25).unwrap(), 40.0);
        // a borda comum é a do bloco que vem depois na grade (leste/sul)
        assert!((d.altitude(-7.25, -35.0).unwrap() - 20.0).abs() < 1e-9);
        assert!(d.altitude(-9.5, -35.0).is_err(), "fora do mosaico");
        // falta um bloco do retângulo; bloco repetido
        assert!(Srtm::mosaico(vec![bloco(1, -7.0, -36.0), bloco(2, -8.0, -35.0)]).is_err());
        assert!(Srtm::mosaico(vec![bloco(1, -7.0, -36.0), bloco(2, -7.0, -36.0)]).is_err());
    }

    #[test]
    fn relevo_um_bloco_ou_varios() {
        let r = |s: &str| toml::from_str::<Relevo>(s).unwrap().blocos();
        assert_eq!(
            r("arquivo = \"S23W044.hgt.gz\"
lat_norte = -22.0
lon_oeste = -44.0
amostras = 3601")
            .unwrap(),
            vec![("S23W044.hgt.gz".to_owned(), -22.0, -44.0)]
        );
        assert_eq!(
            r("arquivos = [\"S09W036.hgt.gz\", \"S09W035.hgt.gz\"]
amostras = 3601")
            .unwrap(),
            vec![
                ("S09W036.hgt.gz".to_owned(), -8.0, -36.0),
                ("S09W035.hgt.gz".to_owned(), -8.0, -35.0)
            ]
        );
        assert!(r("amostras = 3601").is_err());
        assert!(
            r("arquivo = \"S23W044.hgt.gz\"
arquivos = [\"S09W035.hgt.gz\"]
amostras = 3601")
            .is_err()
        );
    }

    #[test]
    fn media_por_area_suaviza_e_ignora_vazio() {
        // 3x3 com um pico no meio: a janela inteira dá a média; vazio conta 0.
        let v: [i16; 9] = [10, 10, 10, 10, 100, 10, 10, 10, VAZIO];
        let raw: Vec<u8> = v.iter().flat_map(|x| x.to_be_bytes()).collect();
        let d = Srtm::de_bytes(&raw, 3, -22.0, -44.0).unwrap();
        assert_eq!(d.altitude_media(-22.5, -43.5, 1.0, 1.0), 170.0 / 9.0);
        assert_eq!(d.altitude_media(-22.5, -43.5, 0.0, 0.0), 100.0);
    }

    #[test]
    fn pixel_inverte_a_formula_do_importador() {
        let m = mapa();
        assert_eq!(pixel(-5.0, &m), 0);
        assert_eq!(pixel(0.0, &m), 0);
        // 1 m -> 0,5 u -> p = 1,25 -> 1 -> h = 0: terra no nível do mar.
        assert_eq!(pixel(1.0, &m), 1);
        // 800 m -> 400 u -> p = 201 -> h = (201-1)*2 = 400.
        assert_eq!(pixel(800.0, &m), 201);
        assert_eq!(pixel(5000.0, &m), 255);
    }

    #[test]
    fn pcx_e_lido_pelo_importador_do_motor() {
        let (w, h) = (6, 3);
        let px: Vec<u8> = vec![
            0, 0, 0, 0, 200, 200, // corrida e valor >= 0xC0
            1, 2, 3, 4, 5, 6, //
            255, 255, 255, 255, 255, 255,
        ];
        let raw = pcx_cinza(w, h, &px);
        let img = rt2_sim::editor_pcx::Pcx::parse(&raw).unwrap();
        assert_eq!(img.stride, w);
        assert_eq!(img.rows, h);
        assert_eq!(img.planes.len(), 1);
        assert_eq!(img.planes[0], px);
        // Paleta de cinza: luminância (R+G+B)/3 = o próprio índice.
        let pal = img.palette.unwrap();
        assert_eq!(&pal[200 * 3..200 * 3 + 3], &[200, 200, 200]);
        // E as alturas que o importador tira dela (escala 200%): h = (p - 1) * 2.
        let alt = rt2_sim::editor_pcx::heights(
            &rt2_sim::editor_pcx::Pcx::parse(&raw).unwrap(),
            w - 1,
            h - 1,
            200,
        );
        assert_eq!(alt[0], -2); // p = 0 -> mar
        assert_eq!(alt[w + 1], 2); // p = 2
        assert_eq!(alt[2 * w + 3], 508); // p = 255
    }

    #[test]
    fn condicao_troca_nomes_por_ids() {
        let id = |n: &str| match n {
            "Fragoso" => Some(3),
            "Raiz da Serra" => Some(4),
            _ => None,
        };
        assert_eq!(
            resolver_condicao(
                "CompanyTerritoryConnectedToCity({Fragoso}) and GameYearMonth<=185406",
                id
            )
            .unwrap(),
            "CompanyTerritoryConnectedToCity(3) and GameYearMonth<=185406"
        );
        assert_eq!(
            resolver_condicao("A({Raiz da Serra})+B({Fragoso})", id).unwrap(),
            "A(4)+B(3)"
        );
        assert!(resolver_condicao("A({Petrópolis})", id).is_err());
        assert!(resolver_condicao("A({Fragoso", id).is_err());
        assert_eq!(
            resolver_condicao("GameYear>=1857", id).unwrap(),
            "GameYear>=1857"
        );
    }

    #[test]
    fn receita_rejeita_largura_par_e_recorte_invertido() {
        let base = r#"
[mapa]
nome = "x"
ano_inicial = 1852
norte = -22.0
sul = -23.0
oeste = -44.0
leste = -43.0
largura = 99
altura = 100
metros_por_unidade = 2.0
escala_importacao = 200
[relevo]
arquivo = "a"
lat_norte = -22.0
lon_oeste = -44.0
amostras = 3601
[pintura]
mangue_ate_m = 4
mangue_distancia_tiles = 3
floresta_acima_m = 40
floresta_rampa_min = 0.04
tipo_arvore = 1
[[lugar]]
nome = "Magé"
tipo = "cidade"
lat = -22.5
lon = -43.5
"#;
        let r = Receita::ler(base).unwrap();
        assert_eq!(r.lugares[0].nome, "Magé");
        assert!(Receita::ler(&base.replace("largura = 99", "largura = 98")).is_err());
        assert!(Receita::ler(&base.replace("norte = -22.0", "norte = -24.0")).is_err());

        // Indústria por coordenada ou perto de um lugar (deslocamento em tiles, padrão 0).
        let com_industrias = format!(
            "{base}{}",
            r#"
[cenario]
descricao = "x"
locomotivas = [4]
[[cenario.industria]]
nome = "Engenho"
forma = 79
perto_de = "Magé"
dx = -1
dy = 2
[[cenario.industria]]
nome = "Porto"
forma = 84
lat = -22.5
lon = -43.5
"#
        );
        let r = Receita::ler(&com_industrias).unwrap();
        let ind = &r.cenario.as_ref().unwrap().industrias;
        assert_eq!(ind[0].perto_de.as_deref(), Some("Magé"));
        assert_eq!((ind[0].dx, ind[0].dy), (-1, 2));
        assert_eq!((ind[1].lat, ind[1].dx), (Some(-22.5), 0));
        assert!(
            r.cenario.as_ref().unwrap().ativar_cargas.is_empty(),
            "padrão: nenhuma"
        );
        let com_cargas = com_industrias.replace(
            "locomotivas = [4]",
            "locomotivas = [4]
ativar_cargas = [21]
permitir = [6, 7]",
        );
        let r = Receita::ler(&com_cargas).unwrap();
        let c = r.cenario.unwrap();
        assert_eq!(c.ativar_cargas, vec![21]);
        assert_eq!(c.permitir, vec![6, 7]);
    }

    #[test]
    fn progressao_de_locomotivas() {
        let m = [
            (true, 1837, 1857),
            (true, 1855, 1895),
            (false, 1865, 1910),
            (true, 1868, 1903),
        ];
        let p = progressao(&m, &[0, 1, 3], 1855).unwrap();
        assert_eq!(p.no_inicio, vec![0, 1]);
        assert_eq!(p.chegam, vec![(3, 1868)]);
        assert_eq!(p.saem, vec![(0, 1857), (1, 1895), (3, 1903)]);
        assert!(progressao(&m, &[2], 1870).is_err(), "desabilitada");
        assert!(progressao(&m, &[0], 1860).is_err(), "saiu de linha");
        assert!(progressao(&m, &[3], 1855).is_err(), "nenhuma no início");
        assert!(progressao(&m, &[9], 1855).is_err(), "fora da tabela");
    }
}
