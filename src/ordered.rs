//! An ordered map and an ordered set that are one sorted list each.
//!
//! The compiler keeps some thirty kinds of small tables. Those of the standard
//! library bring their whole tree for each kind of entry, and a sort where one
//! is collected: that was a quarter of the code the crate is built from. These
//! do the same with a search and a `Vec::insert`. An entry behind all others,
//! as registers come, goes to the end at once; one before many others moves
//! them, so a table that a large program fills in another order stays a tree.

use std::borrow::Borrow;
use std::ops::Index;

/// Like `BTreeMap`, which has the documentation of each function.
#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct Map<K, V>(Vec<(K, V)>);

impl<K, V> Default for Map<K, V> {
    fn default() -> Self {
        Map(Vec::new())
    }
}

impl<K: Ord, V> Map<K, V> {
    pub(crate) fn new() -> Self {
        Map(Vec::new())
    }

    /// Where the entry of this key is, or where it would go.
    fn find<Q: Ord + ?Sized>(&self, key: &Q) -> Result<usize, usize>
    where
        K: Borrow<Q>,
    {
        match self.0.last() {
            Some(last) if last.0.borrow() < key => Err(self.0.len()),
            _ => self.0.binary_search_by(|e| e.0.borrow().cmp(key)),
        }
    }

    pub(crate) fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.find(key).ok().map(|k| &self.0[k].1)
    }

    pub(crate) fn contains_key<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.find(key).is_ok()
    }

    pub(crate) fn insert(&mut self, key: K, value: V) -> Option<V> {
        match self.find(&key) {
            Ok(k) => Some(std::mem::replace(&mut self.0[k].1, value)),
            Err(k) => {
                self.0.insert(k, (key, value));
                None
            }
        }
    }

    pub(crate) fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        self.find(key).ok().map(|k| self.0.remove(k).1)
    }

    /// `entry(key).or_insert(value)`.
    pub(crate) fn or_insert(&mut self, key: K, value: V) -> &mut V {
        let k = self.find(&key).unwrap_or_else(|k| {
            self.0.insert(k, (key, value));
            k
        });
        &mut self.0[k].1
    }

    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        self.0.retain(|(k, v)| keep(k, v));
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&K, &V)> + Clone {
        self.0.iter().map(|(k, v)| (k, v))
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &K> + Clone {
        self.0.iter().map(|e| &e.0)
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &V> + Clone {
        self.0.iter().map(|e| &e.1)
    }

    pub(crate) fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.0.iter_mut().map(|e| &mut e.1)
    }
}

impl<K, V> IntoIterator for Map<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<K: Ord, V> FromIterator<(K, V)> for Map<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let mut all = Map::new();
        for (key, value) in entries {
            all.insert(key, value);
        }
        all
    }
}

impl<K: Ord + Borrow<Q>, V, Q: Ord + ?Sized> Index<&Q> for Map<K, V> {
    type Output = V;

    fn index(&self, key: &Q) -> &V {
        self.get(key).expect("the key is in the map")
    }
}

/// Like `BTreeSet`.
#[derive(Clone, PartialEq)]
pub(crate) struct Set<T>(Map<T, ()>);

impl<T> Default for Set<T> {
    fn default() -> Self {
        Set(Map::default())
    }
}

impl<T: Ord> Set<T> {
    pub(crate) fn new() -> Self {
        Set(Map::new())
    }

    /// Whether it was not there.
    pub(crate) fn insert(&mut self, item: T) -> bool {
        self.0.insert(item, ()).is_none()
    }

    pub(crate) fn remove<Q: Ord + ?Sized>(&mut self, item: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.0.remove(item).is_some()
    }

    pub(crate) fn contains<Q: Ord + ?Sized>(&self, item: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.0.contains_key(item)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &T> + Clone {
        self.0.keys()
    }

    pub(crate) fn intersection<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a T> {
        self.iter().filter(|item| other.contains(*item))
    }

    pub(crate) fn difference<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a T> {
        self.iter().filter(|item| !other.contains(*item))
    }

    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.0.retain(|item, ()| keep(item));
    }

    pub(crate) fn is_disjoint(&self, other: &Self) -> bool {
        self.intersection(other).next().is_none()
    }
}

impl<T: Ord + Clone> Set<T> {
    /// What is in one of the two or in both.
    pub(crate) fn union(&self, other: &Self) -> Self {
        let (large, small) = match self.len() < other.len() {
            true => (other, self),
            false => (self, other),
        };
        let mut all = large.clone();
        all.extend(small.iter().cloned());
        all
    }
}

impl<T: Ord> Extend<T> for Set<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        for item in items {
            self.insert(item);
        }
    }
}

impl<'a, T: Ord + Copy> Extend<&'a T> for Set<T> {
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, items: I) {
        for item in items {
            self.insert(*item);
        }
    }
}

impl<T: Ord> FromIterator<T> for Set<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        let mut all = Set::new();
        all.extend(items);
        all
    }
}

impl<'a, T> IntoIterator for &'a Set<T> {
    type Item = &'a T;
    type IntoIter = std::iter::Map<std::slice::Iter<'a, (T, ())>, fn(&(T, ())) -> &T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0 .0.iter().map(|e| &e.0)
    }
}

impl<T> IntoIterator for Set<T> {
    type Item = T;
    type IntoIter = std::iter::Map<std::vec::IntoIter<(T, ())>, fn((T, ())) -> T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter().map(|e| e.0)
    }
}

#[cfg(test)]
mod tests {
    use super::Map;
    use std::collections::BTreeMap;

    /// The same calls on both, in an order that goes up, down and to
    /// entries that are there.
    #[test]
    fn it_does_what_a_tree_does() {
        let (mut ours, mut tree) = (Map::new(), BTreeMap::new());
        for n in 0..2000_u64 {
            let key = (n * n * 31 + n) % 97;
            match n % 7 {
                0 | 1 => assert_eq!(ours.remove(&key), tree.remove(&key)),
                2 => {
                    *ours.or_insert(key, 5) += n;
                    *tree.entry(key).or_insert(5) += n;
                }
                3 if n % 21 == 3 => {
                    ours.retain(|k, v| (k + v) % 3 != 0);
                    tree.retain(|k, v| (*k + *v) % 3 != 0);
                }
                _ => {
                    assert_eq!(ours.insert(key, n), tree.insert(key, n));
                }
            }
            assert_eq!(ours.get(&key), tree.get(&key));
            assert_eq!(ours.contains_key(&(key + 1)), tree.contains_key(&(key + 1)));
            assert!(ours.iter().eq(&tree));
        }
        assert!(tree.len() > 9 && ours.len() == tree.len() && !ours.is_empty());
        assert!(ours.keys().eq(tree.keys()) && ours.values().eq(tree.values()));
        let (key, value) = ours.iter().next().expect("an entry");
        assert_eq!(ours[key], *value);
        assert!(ours.into_iter().eq(tree));
    }

    #[test]
    fn of_two_entries_with_one_key_the_last_counts() {
        let entries = [(3, 'c'), (1, 'a'), (3, 'd'), (2, 'b')];
        let ours: Map<i32, char> = entries.into_iter().collect();
        assert!(ours
            .into_iter()
            .eq(entries.into_iter().collect::<BTreeMap<_, _>>()));
    }
}
