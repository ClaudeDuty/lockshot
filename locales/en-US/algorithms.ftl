## Choosing a new gallery's algorithms

algorithm-label = Public-key algorithm
algorithm-later = It protects each capture's key. You can change it later in the gallery's Settings.
algorithm-advanced = Advanced Options
algorithm-cipher-label = Cipher
algorithm-hash-label = Key derivation hash

# $name: an algorithm's name, in the list where it is the recommended choice.
algorithm-recommended = { $name } (Recommended)
# Algorithm names are the same in every language.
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

algorithm-note-ml-kem-1024 = Post-quantum (FIPS 203), the key exchange CNSA 2.0 requires.
algorithm-note-ml-kem-768 = Post-quantum (FIPS 203), at a lower security level than ML-KEM-1024.
algorithm-note-x-wing = Hybrid: it only falls if both X25519 and ML-KEM-768 fall, which guards against a flaw not yet known in ML-KEM.
algorithm-note-curve = Elliptic curve, fast and well established.
algorithm-note-nist = NIST elliptic curve.
algorithm-note-p-384 = NIST elliptic curve, the default of CNSA 1.0.
algorithm-note-rsa = RSA with OAEP padding. Creating the key takes a few seconds.
algorithm-note-cnsa = With these choices, the whole gallery follows the CNSA 2.0 profile.
algorithm-warning-quantum = Does not protect against quantum computers: a copy of the gallery kept today could be read once they exist.
algorithm-warning-rsa = The RSA library can leak the key through timing (the Marvin attack), which needs someone measuring this computer while it decrypts. It also skips one check of the padding when decrypting.
