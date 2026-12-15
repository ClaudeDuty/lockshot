## As Configurações da galeria: nome, senhas e chaves

settings-window-title = { $name } – Configurações da galeria
settings-page-general = Geral
settings-page-passwords = Senhas
settings-page-security = Segurança
settings-close = Fechar

settings-name = Nome
settings-rename = Renomear
settings-renamed = A galeria foi renomeada.
settings-details = Detalhes
settings-folder = Pasta
settings-created = Criada
settings-moment = { $day } de { $month ->
    [1] janeiro
    [2] fevereiro
    [3] março
    [4] abril
    [5] maio
    [6] junho
    [7] julho
    [8] agosto
    [9] setembro
    [10] outubro
    [11] novembro
   *[12] dezembro
} de { $year }, às { $time }
settings-captures = Capturas
settings-size = Espaço em disco
settings-size-value = { $unit ->
    [kb] { $whole } KB
    [mb] { $whole },{ $fraction } MB
   *[gb] { $whole },{ $fraction } GB
}
settings-passwords-count = Senhas
settings-algorithms = Algoritmos
settings-unknown = Desconhecido

settings-passwords-intro = Cada senha abre a galeria inteira, e uma galeria tem até 8. Os rótulos ficam guardados sem cifra, então não devem dar pistas das senhas. Cópias da pasta da galeria feitas antes de uma mudança continuam abrindo com as senhas que tinham.
settings-first-password = Senha Principal
settings-password-unnamed = Senha { $number }
settings-password-change = Trocar…
settings-password-remove = Remover…
settings-password-add = Adicionar Senha…
settings-form-add = Adicionar uma senha
settings-form-change = Trocar “{ $label }”
settings-form-remove = Remover “{ $label }”
settings-label = Rótulo
settings-new-password = Nova senha
settings-repeat-password = Repita a nova senha
settings-current-password = Uma das senhas da galeria
settings-change-note = Deixe a nova senha vazia para trocar só o rótulo.
settings-form-save = Salvar
settings-form-remove-confirm = Remover
settings-working = Trabalhando…
settings-password-added = A senha foi adicionada.
settings-password-changed = A senha foi trocada.
settings-password-renamed = O rótulo foi trocado.
settings-password-removed = A senha foi removida.
settings-master-progress = { $total ->
    [one] Trocando a chave mestra: { $done } de 1 captura.
   *[other] Trocando a chave mestra: { $done } de { $total } capturas.
}
settings-page-master = Chave Mestra
settings-master-intro = Trocar a chave mestra cria uma chave mestra e um par de chaves novos e assina a galeria de novo. Uma senha antiga, ou uma cópia antiga da pasta da galeria, não abre mais nada salvo daqui em diante. Todas as senhas atuais são removidas, e a galeria passa a abrir só com as senhas novas que você cadastrar aqui.
settings-master-current = Uma das senhas atuais
settings-master-new = Senhas novas
settings-master-add = Adicionar Outra Senha
settings-master-remove = Remover
settings-master-change = Trocar a Chave Mestra
settings-master-changed = { $count ->
    [one] A chave mestra foi trocada. A galeria agora abre só com a senha nova.
   *[other] A chave mestra foi trocada. A galeria agora abre só com as { $count } senhas novas.
}
settings-master-pin-failed = A chave mestra foi trocada, e a galeria agora abre só com as senhas novas, mas o Lockshot não conseguiu registrar a nova chave no lockshot.toml. As capturas não são guardadas até a galeria ser aberta de novo.
settings-error-master-empty = Digite cada senha nova, ou remova a que ficou vazia.
settings-error-master-repeated = Duas das senhas novas são iguais. Cada uma precisa ser diferente.
settings-error-same-password = Cada senha nova precisa ser diferente de todas as senhas que esta galeria já tem.
settings-master-damaged-versions = { $count ->
    [one] Uma captura tem uma versão antiga danificada, então a chave mestra não pode mudar. Abra as versões das capturas reeditadas para achá-la, e exclua a captura antes.
   *[other] { $count } capturas têm uma versão antiga danificada, então a chave mestra não pode mudar. Abra as versões das capturas reeditadas para achá-las, e exclua as capturas antes.
}
settings-error-last = Uma galeria fica sempre com pelo menos uma senha.
settings-error-too-many = Uma galeria tem no máximo 8 senhas.
settings-error-label = Um rótulo precisa ter de 1 a 50 caracteres.
settings-error-failed = O Lockshot não conseguiu mudar as senhas. Nada foi alterado.

settings-security-intro = Trocar as chaves passa todas as capturas para um novo par de chaves, sem cifrar as imagens de novo. Com os mesmos algoritmos, só cria um novo par de chaves. Protege o que for capturado daqui em diante: cópias da pasta da galeria feitas antes continuam como estavam, e não ajuda se uma senha vazou.
settings-security-current = Em uso
settings-security-algorithm = Novo algoritmo de chave pública
settings-security-password = Uma das senhas da galeria
settings-security-change = Trocar as Chaves
settings-security-progress = { $total ->
    [one] Trocando as chaves: { $done } de 1 captura.
   *[other] Trocando as chaves: { $done } de { $total } capturas.
}
settings-security-done = As chaves foram trocadas. As novas capturas usam { $algorithms }.
settings-security-not-clean = Esta galeria tem alertas para ver antes (uma captura ou uma chave alterada ou removida no disco). Veja-os na galeria e depois troque as chaves.
settings-security-unreadable = { $count ->
    [one] Uma captura não pode ser lida, então as chaves não podem mudar. Exclua-a antes.
   *[other] { $count } capturas não podem ser lidas, então as chaves não podem mudar. Exclua-as antes.
}
settings-security-failed = O Lockshot não conseguiu trocar as chaves. Nada foi alterado.
settings-security-pin-failed = As chaves foram trocadas, mas o Lockshot não conseguiu registrar a nova chave no lockshot.toml. As capturas não são guardadas até a galeria ser aberta de novo.
