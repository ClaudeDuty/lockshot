# Linha de comando

O `lockshot-cli.exe` trabalha com galerias a partir de um terminal. É uma ferramenta avançada: as mensagens
dele são só em inglês, e os programas com janelas cobrem o uso do dia a dia.

Deixe-o na mesma pasta do `lockshot.exe`. Os dois usam o mesmo `lockshot.toml` e, por isso, a mesma lista de
galerias.

```text
lockshot-cli init      <pasta> <nome> [--suite <kem>,<kdf>,<aead>]
lockshot-cli galleries
lockshot-cli activate  <pasta>
lockshot-cli forget    <pasta>
lockshot-cli add       <pasta> <imagem.png>
lockshot-cli list      <pasta>
lockshot-cli export    <pasta> <id da captura> <saida.png>
lockshot-cli fill      <pasta|active> <quantidade> [opções]
```

`<pasta>` é sempre a pasta da própria galeria, a que tem o `gallery.lockshot` dentro. Use aspas em caminhos e
nomes com espaços.

Um comando que dá certo termina com o código 0. Um que falha diz por quê e termina com 1.

## Senhas

`init`, `list` e `export` pedem a senha e não a mostram enquanto você digita. Ela nunca é um argumento, então
não vai parar no histórico do terminal.

Um script pode enviá-la pela entrada padrão, uma linha para cada pergunta. Pense bem antes de fazer isso: a
senha passa a ter de ficar guardada em algum lugar.

## init: criar uma galeria

```powershell
.\lockshot-cli.exe init "D:\Capturas\Trabalho" "Trabalho"
```

Cria a pasta, ou usa uma vazia, pede a nova senha duas vezes e acrescenta a galeria à lista. A primeira
galeria passa a ser a ativa.

`--suite` escolhe outros algoritmos, sempre os três juntos, nesta ordem:

| Parte | Opções, com o padrão em negrito |
| --- | --- |
| Chave pública | **`mlkem1024`**, `mlkem768`, `xwing`, `x25519`, `x448`, `p256`, `p384`, `p521`, `rsa3072`, `rsa4096` |
| Derivação de chaves | `sha256`, **`sha384`**, `sha512` |
| Cifra | **`aes256gcm`**, `chacha20poly1305`, `serpent`, `twofish`, `camellia` |

```powershell
.\lockshot-cli.exe init "D:\Capturas\Trabalho" "Trabalho" --suite xwing,sha512,chacha20poly1305
```

## galleries, activate, forget: a lista

```powershell
.\lockshot-cli.exe galleries
```

Lista as galerias que o Lockshot conhece, com `*` na ativa, que recebe as capturas novas. Uma galeria cuja
pasta sumiu mostra `(not found)`.

- `activate <pasta>` torna ativa uma galeria da lista.
- `forget <pasta>` tira uma galeria da lista. Os arquivos dela ficam onde estão.

Nenhum deles precisa de senha.

## add: pôr uma imagem numa galeria

```powershell
.\lockshot-cli.exe add "D:\Capturas\Trabalho" imagem.png
```

Guarda um PNG como captura, sem a senha, e mostra o identificador dela. O arquivo original continua onde
está, sem cifra.

## list: ver o que há numa galeria

```powershell
.\lockshot-cli.exe list "D:\Capturas\Trabalho"
```

Mostra uma linha por captura, das mais novas às mais antigas: o identificador (32 caracteres), a ordem e os
detalhes em JSON, com a data em segundos desde 1970. `new` marca uma que chegou desde a última vez que a
galeria foi aberta, e `TAMPERED` uma cujos arquivos foram alterados. Linhas que começam com `ALERT` merecem
a mesma atenção dos [avisos da galeria](gallery.md#avisos).

Listar conta como abrir a galeria: as capturas mostradas como `new` não são mais novas na próxima vez.

## export: tirar uma imagem

```powershell
.\lockshot-cli.exe export "D:\Capturas\Trabalho" 679649db909942286159e97329f7d008 saida.png
```

> **Não é o mesmo que Exportar na galeria.** Ele grava a tela guardada como foi congelada: a **tela
> inteira**, não só a região que você escolheu, e **sem anotações nem censuras**. Tudo o que você tinha
> escondido fica visível nela. Para ter a imagem pronta, exporte pela janela da galeria.

O arquivo não é cifrado, e um arquivo que já exista com esse nome é substituído.

## fill: capturas de teste

Cria capturas de retângulos coloridos aleatórios, para experimentar a galeria. Elas se misturam com as suas,
então use uma galeria feita para testes.

```powershell
.\lockshot-cli.exe fill "D:\Capturas\Teste" 50 --random 6m
```

| Opção | As capturas são datadas |
| --- | --- |
| Nenhuma | De hoje |
| `--date 2026-12-01` | Desse dia |
| `--random` | De dias aleatórios dos últimos 30 |
| `--random 90d`, ou `6m`, ou `2y` | De dias aleatórios desse período |
| `--from 2026-11-01 --to 2026-11-30` | De dias aleatórios entre os dois |

`--screen 2560x1440` define o tamanho das telas de mentira, e `--screen random` varia. Sem isso, elas têm o
tamanho do seu monitor principal. `active` no lugar da pasta quer dizer a galeria ativa. Um comando cria até
1000.
