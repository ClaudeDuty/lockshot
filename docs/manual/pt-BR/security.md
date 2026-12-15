# Segurança e backup

## Em resumo

- Suas capturas ficam guardadas cifradas, e só a sua senha as abre.
- Capturar não precisa da senha. Qualquer um pode colocar uma captura na galeria, mas só a senha tira uma
  de lá.
- **Se você perder todas as senhas, as capturas estão perdidas.** Não há recuperação nem porta dos fundos.

## O que dá para ver sem a senha

Quem tem acesso à pasta da galeria vê o nome da galeria, os rótulos das senhas, quantas capturas existem, o
tamanho aproximado delas e quando os arquivos foram gravados. As imagens, as anotações e os detalhes de cada
captura não podem ser lidos.

## O que o Lockshot não protege

- **Arquivos que você salva ou exporta.** São PNGs comuns.
- **O que você copia.** Fica na área de transferência até outra coisa tomar o lugar, e qualquer programa
  pode lê-la.
- **Uma galeria aberta.** Enquanto ela está desbloqueada, um programa malicioso rodando na sua conta poderia
  ler o que você lê. Feche a galeria quando terminar.
- **Cópias antigas da pasta.** Elas continuam abrindo com as senhas que tinham.
- **Partes escondidas, dentro da galeria.** Veja
  [O que a censura protege e o que não protege](text-and-redaction.md#o-que-a-censura-protege-e-o-que-não-protege).

O Lockshot não passou por uma auditoria independente.

## Escolher uma senha

O comprimento é o que mais conta. Várias palavras aleatórias, ou uma senha longa de um gerenciador de
senhas, são uma boa escolha. O Lockshot torna cada tentativa lenta, mas isso não salva uma senha curta ou
comum.

## Fazer backup

Uma galeria é uma pasta, com um arquivo chamado `gallery.lockshot` e uma pasta chamada `blobs`. Os dois são
necessários.

1. Feche a galeria e não capture nada durante a cópia.
2. Copie a **pasta inteira** para outra unidade ou para um serviço na nuvem. Lá ela continua cifrada.
3. Para usar a cópia, escolha **Adicionar Galeria Existente…** na galeria e indique a pasta dela.

Faça isso de vez em quando: não há backup automático. Guarde a senha num lugar diferente do backup.

Evite manter a galeria de todo dia numa pasta que um serviço sincroniza entre computadores. Ele pode copiar
uma mudança pela metade ou misturar arquivos dos dois lados. Copiar para lá uma galeria fechada não tem
problema.

## Se alguém descobriu a sua senha

1. [Troque a chave mestra](gallery-settings.md#chave-mestra). Trocar só a senha não basta.
2. Faça um novo backup e apague os antigos.
3. Considere que essa pessoa pode ler o que estava em qualquer cópia da pasta que ela tenha feito.

## Os algoritmos

Por padrão, uma galeria usa ML-KEM-1024, HKDF-SHA-384 e AES-256-GCM, uma combinação feita para resistir a
futuros computadores quânticos, e Argon2id para a senha. As outras opções, oferecidas ao criar a galeria e
nas configurações dela, são para quem tem uma necessidade específica. As que não estão preparadas para
computadores quânticos mostram um aviso.

O formato dos arquivos está descrito em [FORMAT.md](../../FORMAT.md), em inglês.
