//! Ed25519 / SHA-512 against published test vectors (RFC 8032 §7.1, FIPS 180-4) and the JWT's shape.
use adapter_coinbase_public::auth::*;

fn hex(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() }
fn seed(s: &str) -> [u8; 32] { hex(s).try_into().unwrap() }

#[test]
fn sha512_abc() {
    let h = sha512(&[b"abc"]);
    assert_eq!(h.to_vec(), hex("ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"));
    let long = vec![b'a'; 200];
    assert_eq!(sha512(&[&long[..100], &long[100..]]), sha512(&[&long]), "parts are joined");
}

#[test]
fn rfc8032_vectors() {
    // TEST 1 (empty message)
    let s1 = seed("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
    assert_eq!(public_key(&s1).to_vec(), hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"));
    assert_eq!(sign(&s1, b"").to_vec(), hex("e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"));
    // TEST 2 (one byte 0x72)
    let s2 = seed("4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb");
    assert_eq!(public_key(&s2).to_vec(), hex("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c"));
    assert_eq!(sign(&s2, &[0x72]).to_vec(), hex("92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00"));
    // TEST 3 (two bytes af82)
    let s3 = seed("c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7");
    assert_eq!(public_key(&s3).to_vec(), hex("fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025"));
    assert_eq!(sign(&s3, &[0xaf, 0x82]).to_vec(), hex("6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a"));
}

#[test]
fn coinbase_secret_and_jwt() {
    let s1 = seed("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
    let mut both = s1.to_vec();
    both.extend(public_key(&s1));
    // standard base64 of the 64 bytes, as Coinbase shows it
    let b64 = { let u = b64url(&both); let mut s = u.replace('-', "+").replace('_', "/"); while s.len() % 4 != 0 { s.push('='); } s };
    assert_eq!(seed_of(&b64).unwrap(), s1);
    assert_eq!(b64_decode(&b64).unwrap(), both);
    let mut bad = both.clone();
    bad[40] ^= 1;
    let bad64 = b64url(&bad).replace('-', "+").replace('_', "/");
    assert!(seed_of(&bad64).unwrap_err().contains("public half"));
    assert!(seed_of("-----BEGIN EC PRIVATE KEY-----\nMHc…\n-----END EC PRIVATE KEY-----").unwrap_err().starts_with("ecdsa_key"));
    let t = jwt("organizations/o/apiKeys/k", &s1, "get", "/api/v3/brokerage/accounts?limit=250", 1_700_000_000, "abc");
    let parts: Vec<&str> = t.split('.').collect();
    assert_eq!(parts.len(), 3);
    let claims = String::from_utf8(b64_decode(parts[1]).unwrap()).unwrap();
    assert!(claims.contains(r#""uri":"GET api.coinbase.com/api/v3/brokerage/accounts""#) && claims.contains(r#""exp":1700000120"#) && claims.contains(r#""iss":"cdp""#), "{claims}");
    let header = String::from_utf8(b64_decode(parts[0]).unwrap()).unwrap();
    assert!(header.contains(r#""alg":"EdDSA""#) && header.contains(r#""kid":"organizations/o/apiKeys/k""#));
    assert_eq!(b64_decode(parts[2]).unwrap(), sign(&s1, format!("{}.{}", parts[0], parts[1]).as_bytes()).to_vec());
    assert_eq!(nonce().len(), 32);
    assert_ne!(nonce(), nonce());
}
