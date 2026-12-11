# repo2md

Versão em Rust do [dir2md](https://git.tre-pa.jus.br/sdc/tools/dir2md.git). Converte uma pasta em um único Markdown e reconstitui a pasta a partir desse arquivo.

## Uso

```text
repo2md md  <pasta_origem> <arquivo.md>
repo2md dir <arquivo.md> <pasta_destino>
```

`/md` e `/dir` continuam valendo, para o mesmo hábito do dir2md.

## O que entra no Markdown

- Árvore da pasta, com `├──` e `└──`.
- Conteúdo dos arquivos de texto, em UTF-8.
- Pasta excluída aparece na árvore; o que está dentro dela não entra.
- Arquivo binário (pela extensão, ou por byte nulo nos primeiros 8 KB) aparece na árvore e fica de fora do conteúdo.
- Arquivo com mais de 8 MB é ignorado no conteúdo.
- O bloco de cada arquivo abre com uma cerca de pelo menos dez crases. Se o texto já contém essa sequência, a cerca cresce até não colidir. Na mesma linha da cerca de abertura ficam os metadados do arquivo (`eol`, `encoding`, `mtime`). A cerca de fechamento fica só com os crases, para o `/dir` achar o fim. Na restauração, a última quebra de linha é só o separador da cerca.

O Markdown novo usa o marcador `<!-- repo2md v1 -->`. A restauração também aceita arquivos gerados pelo dir2md (`<!-- Dir2Md v1.0 -->`).

## Exclusão

As fontes se somam. Nenhuma substitui a outra, e nenhuma cfg desliga o reconhecimento de repositório.

1. **Repositório** — se a pasta (ou uma subpasta) é um repositório, o metadado correspondente é ignorado mesmo sem `repo2md.cfg` por perto. Git: `.git` com `HEAD`, ou arquivo `.git` começando com `gitdir:`. Subversion: `.svn` com `wc.db`, `format` ou `entries`. Mercurial: `.hg` com `dirstate`, `requires` ou `store`. Uma pasta que só tem esse nome, sem essa estrutura, não é tratada como repositório. Um banco Git (bare ou a própria pasta `.git`) não é embutido.
2. **Global** — `repo2md.cfg` na pasta do executável. Se esse arquivo não existir, o programa lê `dir2md.cfg` no mesmo lugar.
3. **Local** — `repo2md.cfg` ou `dir2md.cfg` na pasta processada ou na pasta ancestral mais próxima. As regras locais são acrescentadas às globais.
4. **`.gitignore`** — o da raiz da pasta processada, quando `@gitignore=on` (padrão). A opção no cfg local prevalece sobre a do cfg global. Regras com `!` são respeitadas.

Sem nenhum cfg, valem estas exclusões padrão: `.idea`, `.vs`, `node_modules`, `target`, `dist`, `build`.

Uma regra pode ser um nome (`.git`), um caminho (`comodos/sala`), um glob (`*.map`, `comodos/*/plantas`) ou um diretório (`node_modules/`).

## Compilar

```text
cargo build --release
```

O executável fica em `target/release/repo2md.exe`. Copie o `repo2md.cfg` para a mesma pasta se quiser as regras globais do repositório em vez das padrão embutidas.
