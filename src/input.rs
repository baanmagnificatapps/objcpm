use anyhow::{Result, ensure};
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, Error, MapAccess, Visitor},
};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

pub const MANIFEST: u64 = 1024 * 1024;
pub const LOCK: u64 = 8 * MANIFEST;

pub fn read<T: DeserializeOwned>(path: &Path, limit: u64) -> Result<T> {
    ensure!(
        path.is_file() && !path.is_symlink(),
        "expected regular file {}",
        path.display()
    );
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= limit,
        "{} exceeds {limit} bytes",
        path.display()
    );
    Ok(serde_json::from_slice(&bytes)?)
}

// Serde rejects duplicate struct fields. Apply the same rule to dynamic keys.
pub fn unique<'de, D: Deserializer<'de>, V: Deserialize<'de>>(
    d: D,
) -> Result<BTreeMap<String, V>, D::Error> {
    struct Map<V>(std::marker::PhantomData<V>);
    impl<'de, V: Deserialize<'de>> Visitor<'de> for Map<V> {
        type Value = BTreeMap<String, V>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an object with unique keys")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut input: A) -> Result<Self::Value, A::Error> {
            let mut map = BTreeMap::new();
            while let Some(key) = input.next_key()? {
                if map.insert(key, input.next_value()?).is_some() {
                    return Err(A::Error::custom("duplicate JSON key"));
                }
            }
            Ok(map)
        }
    }
    d.deserialize_map(Map(std::marker::PhantomData))
}
