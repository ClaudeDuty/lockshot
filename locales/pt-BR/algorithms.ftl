## A escolha dos algoritmos de uma galeria nova

algorithm-label = Algoritmo de chave pública
algorithm-later = Ele protege a chave de cada captura. Dá para trocá-lo depois nas Configurações da galeria.
algorithm-advanced = Opções Avançadas
algorithm-cipher-label = Cifra
algorithm-hash-label = Hash da derivação de chaves

algorithm-recommended = { $name } (Recomendado)
# Os nomes dos algoritmos são iguais em todos os idiomas.
algorithm-ml-kem-1024 = ML-KEM-1024
algorithm-ml-kem-768 = ML-KEM-768
algorithm-x-wing = X-Wing (X25519 + ML-KEM-768)
algorithm-x25519 = X25519
algorithm-x448 = X448
algorithm-p-256 = P-256
algorithm-p-384 = P-384
algorithm-p-521 = P-521
algorithm-rsa-3072 = RSA-OAEP-3072
algorithm-rsa-4096 = RSA-OAEP-4096
algorithm-aes-256-gcm = AES-256-GCM
algorithm-chacha20-poly1305 = ChaCha20-Poly1305
algorithm-serpent-256-gcm = Serpent-256-GCM
algorithm-twofish-256-gcm = Twofish-256-GCM
algorithm-camellia-256-gcm = Camellia-256-GCM
algorithm-hkdf-sha-256 = HKDF-SHA-256
algorithm-hkdf-sha-384 = HKDF-SHA-384
algorithm-hkdf-sha-512 = HKDF-SHA-512

algorithm-note-ml-kem-1024 = Pós-quântico (FIPS 203), a troca de chaves exigida pelo CNSA 2.0.
algorithm-note-ml-kem-768 = Pós-quântico (FIPS 203), num nível de segurança abaixo do ML-KEM-1024.
algorithm-note-x-wing = Híbrido: só cai se o X25519 e o ML-KEM-768 caírem, o que protege contra uma falha ainda desconhecida no ML-KEM.
algorithm-note-curve = Curva elíptica, rápida e consagrada.
algorithm-note-nist = Curva elíptica do NIST.
algorithm-note-p-384 = Curva elíptica do NIST, o padrão do CNSA 1.0.
algorithm-note-rsa = RSA com preenchimento OAEP. Criar a chave leva alguns segundos.
algorithm-note-cnsa = Com estas escolhas, a galeria inteira segue o perfil CNSA 2.0.
algorithm-warning-quantum = Não protege contra computadores quânticos: uma cópia da galeria guardada hoje poderia ser lida quando eles existirem.
algorithm-warning-rsa = A biblioteca do RSA pode vazar a chave pelo tempo de execução (o ataque Marvin), o que exige alguém medindo este computador enquanto ele decifra. Ela também pula uma conferência do preenchimento ao decifrar.
