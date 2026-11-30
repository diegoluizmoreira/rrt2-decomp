//! The medals earned in the campaigns (docs/reference/screens.md B2; scenarios.md 5): which
//! medal the player holds for each of the 18 scenarios of the two campaigns. The original keeps
//! this in the campaign save; the clone keeps one text file next to the saved games, one line
//! per medal: `set index rank` (rank 1 bronze, 2 silver, 3 gold). Only the best medal is kept.

use std::collections::BTreeMap;
use std::path::Path;

/// Medal ranks as stored.
pub const BRONZE: u8 = 1;
pub const SILVER: u8 = 2;
pub const GOLD: u8 = 3;

/// File name inside the saves folder.
pub const FILE: &str = "campaign-medals.txt";

/// Campaign sets: the two of the original, plus the Brazilian one of Ferrovias do Brasil (feature
/// `brasil`, set 2).
pub const SETS: usize = if cfg!(feature = "brasil") { 3 } else { 2 };

/// Ferrovias do Brasil: as medalhas da campanha brasileira (conjunto 2) ficam num arquivo próprio, que
/// a versão sem a feature nunca lê nem regrava (no arquivo comum, ela descartaria o conjunto 2 na
/// próxima gravação; ADR 0010 do projeto).
#[cfg(feature = "brasil")]
pub const FILE_BRASIL: &str = "campaign-medals-fdb.txt";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    medals: BTreeMap<(usize, usize), u8>,
}

impl Progress {
    pub fn parse(text: &str) -> Progress {
        let mut p = Progress::default();
        for line in text.lines() {
            let mut it = line.split_whitespace().map(str::parse::<usize>);
            if let (Some(Ok(set)), Some(Ok(index)), Some(Ok(rank))) =
                (it.next(), it.next(), it.next())
                && set < SETS
                && index < 18
                && (1..=3).contains(&rank)
            {
                p.record(set, index, rank as u8);
            }
        }
        p
    }

    #[cfg_attr(feature = "brasil", allow(dead_code))]
    pub fn render(&self) -> String {
        self.render_sets(|_| true)
    }

    /// The lines of the sets `keep` accepts.
    fn render_sets(&self, keep: impl Fn(usize) -> bool) -> String {
        self.medals
            .iter()
            .filter(|((s, _), _)| keep(*s))
            .map(|((s, i), r)| format!("{s} {i} {r}\n"))
            .collect()
    }

    /// Medal rank of a scenario, if any.
    pub fn medal(&self, set: usize, index: usize) -> Option<u8> {
        self.medals.get(&(set, index)).copied()
    }

    /// Records a medal; true when it is new or better than the one held.
    pub fn record(&mut self, set: usize, index: usize, rank: u8) -> bool {
        let e = self.medals.entry((set, index)).or_insert(0);
        if rank > *e {
            *e = rank;
            true
        } else {
            false
        }
    }

    /// `(gold, silver, bronze)` counts of one campaign.
    pub fn counts(&self, set: usize) -> (usize, usize, usize) {
        let n = |r: u8| {
            self.medals
                .iter()
                .filter(|((s, _), v)| *s == set && **v == r)
                .count()
        };
        (n(GOLD), n(SILVER), n(BRONZE))
    }

    /// Returns the index of the furthest unlocked scenario in a campaign set (0..18).
    /// Scenario 0 is always unlocked. Scenario n requires scenario n - 1 to have been
    /// completed (holding any medal bronze..=gold).
    pub fn furthest_unlocked(&self, set: usize) -> usize {
        let mut idx = 0;
        while idx < 17 && self.medal(set, idx).is_some() {
            idx += 1;
        }
        idx
    }

    pub fn load(dir: &Path) -> Progress {
        #[allow(unused_mut)]
        let mut p = std::fs::read_to_string(dir.join(FILE))
            .map_or_else(|_| Progress::default(), |t| Progress::parse(&t));
        #[cfg(feature = "brasil")]
        if let Ok(t) = std::fs::read_to_string(dir.join(FILE_BRASIL)) {
            for ((s, i), r) in Progress::parse(&t).medals {
                p.record(s, i, r);
            }
        }
        p
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        #[cfg(feature = "brasil")]
        {
            std::fs::write(dir.join(FILE), self.render_sets(|s| s < 2))?;
            std::fs::write(dir.join(FILE_BRASIL), self.render_sets(|s| s >= 2))
        }
        #[cfg(not(feature = "brasil"))]
        std::fs::write(dir.join(FILE), self.render())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_best_medal_is_kept_and_the_file_round_trips() {
        let mut p = Progress::default();
        assert!(p.record(0, 3, SILVER));
        assert!(!p.record(0, 3, BRONZE));
        assert!(p.record(0, 3, GOLD));
        assert!(p.record(1, 0, BRONZE));
        assert_eq!(p.medal(0, 3), Some(GOLD));
        assert_eq!(p.counts(0), (1, 0, 0));
        assert_eq!(Progress::parse(&p.render()), p);

        let mut seq = Progress::default();
        assert_eq!(seq.furthest_unlocked(0), 0);
        seq.record(0, 0, BRONZE);
        assert_eq!(seq.furthest_unlocked(0), 1);
        seq.record(0, 1, SILVER);
        assert_eq!(seq.furthest_unlocked(0), 2);
    }

    #[test]
    fn junk_lines_are_ignored() {
        let p = Progress::parse("x y z\n0 99 3\n0 1 7\n0 1 2\n");
        assert_eq!(p.medal(0, 1), Some(SILVER));
        assert_eq!(p.counts(0), (0, 1, 0));
    }
}

#[cfg(all(test, feature = "brasil"))]
mod fdb_tests {
    use super::*;

    /// Ferrovias do Brasil: o conjunto 2 vai para `FILE_BRASIL` e os conjuntos do jogo ficam sozinhos
    /// no arquivo comum (a versão sem a feature não perde nada ao regravá-lo); uma linha do
    /// conjunto 2 deixada no arquivo comum por uma versão anterior é lida e migrada.
    #[test]
    fn medalhas_brasileiras_em_arquivo_proprio() {
        let dir = std::env::temp_dir().join(format!("fdb-medalhas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Arquivo antigo, com uma medalha brasileira misturada.
        std::fs::write(dir.join(FILE), "0 3 3\n2 0 2\n").unwrap();
        let mut p = Progress::load(&dir);
        assert_eq!(
            p.medal(2, 0),
            Some(SILVER),
            "a linha antiga do conjunto 2 é lida"
        );
        p.record(2, 1, GOLD);
        p.save(&dir).unwrap();
        let comum = std::fs::read_to_string(dir.join(FILE)).unwrap();
        let brasil = std::fs::read_to_string(dir.join(FILE_BRASIL)).unwrap();
        assert_eq!(
            comum, "0 3 3\n",
            "o arquivo comum só tem os conjuntos do jogo"
        );
        assert_eq!(
            brasil, "2 0 2\n2 1 3\n",
            "o conjunto 2 fica no arquivo próprio"
        );
        assert_eq!(Progress::load(&dir), p, "ida e volta");
        std::fs::remove_dir_all(&dir).ok();
    }
}
