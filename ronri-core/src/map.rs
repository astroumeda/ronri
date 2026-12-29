//! A dictionary that remembers the order in which its keys came, as in Python.
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Map<V> {
    at: HashMap<String, usize>,
    items: Vec<(String, V)>,
}
impl<V> Default for Map<V> {
    fn default() -> Self {
        Map { at: HashMap::new(), items: vec![] }
    }
}
impl<V> Map<V> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get(&self, k: &str) -> Option<&V> {
        self.at.get(k).map(|&i| &self.items[i].1)
    }
    pub fn get_mut(&mut self, k: &str) -> Option<&mut V> {
        self.at.get(k).map(|&i| &mut self.items[i].1)
    }
    pub fn has(&self, k: &str) -> bool {
        self.at.contains_key(k)
    }
    pub fn set(&mut self, k: impl Into<String>, v: V) {
        let k = k.into();
        match self.at.get(&k) {
            Some(&i) => self.items[i].1 = v,
            None => {
                self.at.insert(k.clone(), self.items.len());
                self.items.push((k, v));
            }
        }
    }
    /// dict.setdefault
    pub fn keep(&mut self, k: impl Into<String>, v: V) -> &mut V {
        let k = k.into();
        if !self.has(&k) {
            self.set(k.clone(), v);
        }
        self.get_mut(&k).unwrap()
    }
    pub fn retain(&mut self, mut f: impl FnMut(&str, &V) -> bool) {
        self.items.retain(|(k, v)| f(k, v));
        self.index();
    }
    pub fn sort_by_key<K: Ord>(&mut self, mut f: impl FnMut(&V) -> K) {
        self.items.sort_by_key(|x| f(&x.1));
        self.index();
    }
    fn index(&mut self) {
        self.at = self.items.iter().enumerate().map(|(i, x)| (x.0.clone(), i)).collect();
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&String, &V)> {
        self.items.iter().map(|x| (&x.0, &x.1))
    }
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &String> {
        self.items.iter().map(|x| &x.0)
    }
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> {
        self.items.iter().map(|x| &x.1)
    }
    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut V> {
        self.items.iter_mut().map(|x| &mut x.1)
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
impl<V> FromIterator<(String, V)> for Map<V> {
    fn from_iter<T: IntoIterator<Item = (String, V)>>(it: T) -> Self {
        let mut m = Map::new();
        for (k, v) in it {
            m.set(k, v);
        }
        m
    }
}
