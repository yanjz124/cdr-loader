use std::collections::{HashMap, HashSet, VecDeque};

/// Airway connectivity built from `earth_awy.dat`: airway name -> undirected edges between fix idents.
#[derive(Default)]
pub struct Airways {
    seg: HashMap<String, Vec<(String, String)>>,
}

impl Airways {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, name: &str, a: &str, b: &str) {
        self.seg
            .entry(name.to_string())
            .or_default()
            .push((a.to_string(), b.to_string()));
    }

    pub fn contains(&self, name: &str) -> bool {
        self.seg.contains_key(name)
    }

    pub fn count(&self) -> usize {
        self.seg.len()
    }

    /// Return the ordered list of fixes along `name` from `from` to `to`,
    /// EXCLUDING `from` but INCLUDING all intermediates and `to`.
    /// Returns `None` if either endpoint isn't on the airway or no path exists.
    pub fn expand(&self, name: &str, from: &str, to: &str) -> Option<Vec<String>> {
        if from == to {
            return Some(vec![]);
        }
        let edges = self.seg.get(name)?;
        let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
        for (a, b) in edges {
            adj.entry(a).or_default().push(b);
            adj.entry(b).or_default().push(a);
        }
        if !adj.contains_key(from) || !adj.contains_key(to) {
            return None;
        }

        let mut prev: HashMap<&str, &str> = HashMap::new();
        let mut visited: HashSet<&str> = HashSet::new();
        let mut q: VecDeque<&str> = VecDeque::new();
        visited.insert(from);
        q.push_back(from);
        while let Some(cur) = q.pop_front() {
            if cur == to {
                break;
            }
            if let Some(ns) = adj.get(cur) {
                for &n in ns {
                    if visited.insert(n) {
                        prev.insert(n, cur);
                        q.push_back(n);
                    }
                }
            }
        }
        if !visited.contains(to) {
            return None;
        }

        let mut path = vec![to];
        let mut cur = to;
        while cur != from {
            let p = *prev.get(cur)?;
            path.push(p);
            cur = p;
        }
        path.reverse();
        Some(path.into_iter().skip(1).map(|s| s.to_string()).collect())
    }
}
