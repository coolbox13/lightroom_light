use std::collections::HashMap;

/// Compact string interner used to deduplicate repeated photo metadata values
/// (file extensions, camera models, lenses, color labels) across 250k+ photos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Sym(pub u32);

impl Sym {
    pub const EMPTY: Sym = Sym(0);
}

#[derive(Debug, Clone)]
pub struct StringInterner {
    strings: Vec<String>,
    lookup: HashMap<String, Sym>,
}

impl Default for StringInterner {
    fn default() -> Self {
        Self::new()
    }
}

impl StringInterner {
    pub fn new() -> Self {
        let mut lookup = HashMap::new();
        lookup.insert(String::new(), Sym::EMPTY);
        Self {
            strings: vec![String::new()],
            lookup,
        }
    }

    pub fn intern(&mut self, value: &str) -> Sym {
        if value.is_empty() {
            return Sym::EMPTY;
        }
        if let Some(&sym) = self.lookup.get(value) {
            return sym;
        }
        let sym = Sym(self.strings.len() as u32);
        let owned = value.to_string();
        self.strings.push(owned.clone());
        self.lookup.insert(owned, sym);
        sym
    }

    pub fn resolve(&self, sym: Sym) -> &str {
        self.strings
            .get(sym.0 as usize)
            .map(String::as_str)
            .unwrap_or("")
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.strings.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interner_deduplicates_and_resolves() {
        let mut interner = StringInterner::new();
        assert_eq!(interner.intern(""), Sym::EMPTY);
        let a = interner.intern("NEF");
        let b = interner.intern("JPG");
        let a2 = interner.intern("NEF");
        assert_eq!(a, a2);
        assert_ne!(a, b);
        assert_eq!(interner.resolve(a), "NEF");
        assert_eq!(interner.resolve(b), "JPG");
        assert_eq!(interner.resolve(Sym::EMPTY), "");
    }
}
