# Configurações da galeria

Com a galeria aberta, escolha **Configurações** na barra de ferramentas. Elas são da galeria aberta. As do
programa todo estão nas [Preferências](preferences.md).

## Geral

Renomeie a galeria e veja a pasta, quando foi criada, quantas capturas tem, quanto espaço ocupa e os
algoritmos. O nome da galeria pode ser visto sem a senha. Renomear a galeria não renomeia a pasta dela.

## Senhas

Uma galeria tem de 1 a 8 senhas, e cada uma abre tudo. Uma segunda senha é uma boa garantia, caso você
esqueça a primeira.

- **Adicionar Senha…**, **Trocar…** e **Remover…** pedem uma das senhas atuais.
- Para mudar só um rótulo, escolha **Trocar…** e deixe a nova senha vazia.
- A última senha não pode ser removida.

Os rótulos podem ser lidos sem nenhuma senha, então não ponha dicas neles.

> **Trocar uma senha não barra quem já a conhecia.** Uma cópia da pasta da galeria feita antes da troca
> continua abrindo com a senha antiga, e tem as chaves que também abrem as capturas seguintes. Se uma
> senha vazou, troque a [chave mestra](#chave-mestra).

## Segurança

**Trocar as Chaves** dá à galeria um novo par de chaves, com o mesmo algoritmo ou com outro. Serve
principalmente para mudar de algoritmo. Pede uma senha e mostra o andamento. As senhas continuam as mesmas.

Você não precisa fazer isso com frequência, e não ajuda se uma senha vazou.

## Chave mestra

É o que usar **se alguém descobriu uma das suas senhas**.

1. Digite uma das senhas atuais.
2. Preencha a senha nova. **Adicionar Outra Senha** acrescenta mais, até 8. Elas precisam ser diferentes
   entre si e de todas as atuais.
3. Escolha **Trocar a Chave Mestra**.

Todas as senhas atuais são removidas, e a galeria passa a abrir só com as novas. Uma senha antiga, ou uma
cópia antiga da pasta, não abre nada salvo daí em diante.

Isso não desfaz o que alguém já copiou: uma cópia da pasta feita antes continua abrindo com a senha que
tinha, e mostra o que estava nela.

Faça um novo [backup](security.md#fazer-backup) em seguida.
