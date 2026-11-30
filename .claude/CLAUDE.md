# Fork Ferrovias do Brasil (prevalece sobre o CLAUDE.md da raiz)

Este clone é o fork `diegoluizmoreira/rrt2-decomp` usado pelo projeto **Ferrovias do Brasil** (`C:\Users\diego_gi\code\jogos\Ferrovias do Brasil`, ver o `CLAUDE.md` e os ADRs de lá). O `CLAUDE.md` da raiz é do upstream (Linux, `/home/pedryvo`, Wine, MCP `rea`) e fica intocado para não gerar conflito na sincronização. Onde os dois divergem, vale este arquivo.

## Ambiente (Windows 11)
- Jogo original (somente leitura): `RT2_DIR=C:\Program Files\GOG Galaxy\Games\Railroad Tycoon II`. Nunca copiar nada de lá para o repositório (nem para `re/bin/`).
- Build: `cargo build --release -p rt2-game` (o workspace inteiro falha: `rt2-oracle` exige libunicorn).
- Testes: `cargo nextest run --workspace --exclude rt2-oracle --no-fail-fast --success-output immediate` e contar os encerrados cedo com `ferramentas/contar-encerrados-cedo.awk` do projeto (ADR 0006). Teste que imprimiu "skipping" **não** conta como aprovado.
- Sem `nice`, `mold`, Wine, gdb nem Python: ignore `scripts/verify-head.sh`, `scripts/fidelity.py` e os agentes `re-*`/`bulk-labeler` (exigem o MCP `rea` e Linux).
- Arquivos grandes de trabalho (capturas, saves gerados) ficam fora do repositório (`%USERPROFILE%\rrt2-trabalho\` ou a pasta temporária da sessão): eles contêm gráficos do jogo original.

## Branches
- `upstream-sync`: só merges do `upstream` (`pedryvo/rrt2-decomp`); nunca commitar trabalho próprio nela.
- `main`: trabalho do fork. Sincronizar = merge de `upstream-sync` em `main` só com a suíte verde (mesma contagem de aprovados/encerrados cedo).
- Correções genéricas (candidatas a PR no upstream) em branch própria `fix/...` a partir de `upstream-sync`, com linha no `CHANGELOG.md` no formato do upstream; PR público só com autorização do usuário.

## Extensões brasileiras (ADR 0002)
- Código próprio em crates `crates/fdb-*` (o workspace usa `crates/*`, então não é preciso editar o `Cargo.toml` da raiz).
- Ganchos nos crates do upstream: mínimos, atrás da *feature* `brasil`, e com a feature desligada o comportamento é idêntico ao do upstream (testar).
- Mods (ADR 0009 do projeto): `fdb-mods` aplica o pacote de `FDB_MODS` ao carregar as tabelas (`AppState::game_data`), só com `--features brasil`. Ganchos: `state.rs` (campo `mods` e chamada) e `text.rs` (`sobrepor`, `sobrepor_tabela`). Extensão própria: `[[industrias]]` (receitas e nomes) e `[[cargas]]` (nomes), em `fdb-mods/src/cadeias.rs`. Entradas além dos slots fixos: só na G4 (a simulação lê locomotivas e vagões direto da imagem do executável).
- Campanha (ADR 0010 do projeto): com `--features brasil` e `FDB_CAMPANHA`, a tela de campanha ganha o conjunto 2 "Ferrovias do Brasil" (os `.MP2` da pasta, em ordem de nome). Ganchos: `state.rs` (`fdb_campanha`), `menus.rs` (`campaign_list`, `campaign_set_names`, `campaign_set_tip`), `catalog.rs` (`list_maps_dir`), `campaign.rs` (`SETS`). Testes do capítulo 2: `FDB_DPII_MP2`. Build do jogo com o pacote: `cargo build --release -p rt2-game --features brasil`; teste: `cargo nextest run -p rt2-game --features brasil -E "test(fdb_maua)"`.
- Commits: Conventional Commits, como no upstream. Textos do jogo em pt-BR próprios; não reaproveitar `assets/lang/*.toml` como texto do projeto (ADR 0007).
- Licenças: `cargo deny check licenses` com o `deny.toml` da raiz.
