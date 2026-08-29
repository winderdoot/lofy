use std::collections::{HashMap};
use std::hash::Hash;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Graph<T>
where
    T: PartialEq + Eq + Hash + Clone
{
    forward: HashMap<T, Vec<T>>,
    backward: HashMap<T, Vec<T>>,
}

impl<T> Graph<T>
where
    T: PartialEq + Eq + Hash + Clone
{
    pub fn new() -> Self {
        Self {
            forward: HashMap::new(),
            backward: HashMap::new(),
        }
    }

    pub fn add_vertex(&mut self, v: T) {
        self.forward.entry(v.clone()).or_default();
        self.backward.entry(v).or_default();
    }

    pub fn has_vertex(&self, v: &T) -> bool {
        self.forward.contains_key(v) | self.backward.contains_key(v)
    }

    pub fn add_edge(&mut self, from: T, to: T) {
        let f = self.forward.entry(from.clone()).or_default();
        if !f.contains(&to) {
            f.push(to.clone());
        }

        let b = self.backward.entry(to).or_default();
        if !b.contains(&from) {
            b.push(from);
        }
    }

    pub fn remove_edge(&mut self, from: &T, to: &T)  {
        let f = self.forward.entry(from.clone()).or_default();
        f.retain(|e| e != to);

        let b = self.backward.entry(to.clone()).or_default();
        b.retain(|e| e != from);
    }

    pub fn has_edge(&self, from: &T, to: &T) -> bool {
        let Some(neighbors) = self.forward.get(from) else {
            return false;
        };
        neighbors.contains(to)
    }

    pub fn out_deg(&self, from: &T) -> usize {
        self.forward
            .get(from)
            .map(|out| out.len())
            .unwrap_or(0)
    }

    pub fn in_deg(&self, from: &T) -> usize {
        self.backward
            .get(from)
            .map(|out| out.len())
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod test {
    use std::assert_matches;
    use super::*;
    use test_case::test_case;

    #[test]
    fn graph_add_vertex() {
        let mut g = Graph::<u32>::default();
        g.add_vertex(12);
        g.add_vertex(0);

        assert!(g.has_vertex(&12));
        assert!(g.has_vertex(&0));
    }

    #[test]
    fn graph_add_edge_adds_vertex() {
        let mut g = Graph::<u32>::default();
        g.add_edge(12, 0);

        assert!(g.has_vertex(&12));
        assert!(g.has_vertex(&0));
    }

    #[test]
    fn graph_add_edge() {
        let mut g = Graph::<u32>::default();
        g.add_edge(12, 0);

        assert!(g.has_edge(&12, &0));
        assert_eq!(g.has_edge(&0, &12), false);
    }

    #[test]
    fn graph_remove_edge() {
        let mut g = Graph::<u32>::default();
        g.add_edge(12, 0);

        assert!(g.has_edge(&12, &0));
        assert_eq!(g.has_edge(&0, &12), false);

        g.remove_edge(&12, &0);

        assert!(!g.has_edge(&12, &0));
        assert_eq!(g.has_edge(&0, &12), false);
    }

    #[test]
    fn graph_out_deg() {
        let mut g = Graph::<u32>::default();
        g.add_edge(12, 0);

        assert_eq!(g.out_deg(&12), 1);
        assert_eq!(g.out_deg(&0), 0);

        g.remove_edge(&12, &0);

        assert_eq!(g.out_deg(&12), 0);
        assert_eq!(g.out_deg(&0), 0);
    }

    #[test]
    fn graph_in_deg() {
        let mut g = Graph::<u32>::default();
        g.add_edge(12, 0);

        assert_eq!(g.in_deg(&12), 0);
        assert_eq!(g.in_deg(&0), 1);

        g.remove_edge(&12, &0);

        assert_eq!(g.in_deg(&12), 0);
        assert_eq!(g.in_deg(&0), 0);
    }
}