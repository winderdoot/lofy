use std::collections::{HashMap};
use std::fmt::Debug;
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
        self.add_vertex(from.clone());
        self.add_vertex(to.clone());
        
        let f = self.forward.get_mut(&from).unwrap();
        if !f.contains(&to) {
            f.push(to.clone());
        }

        let b = self.backward.get_mut(&to).unwrap();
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

    // probably change the string to some normal Error type
    pub fn sort_topologically(mut self) -> Result<Vec<T>, String> {
        let mut result = Vec::new();
        let mut no_in_edges = Vec::new();

        for (v, in_edges) in &self.backward {
            if in_edges.is_empty() {
                no_in_edges.push(v.clone());
            }
        }

        while !no_in_edges.is_empty() {
            let v = no_in_edges.pop().unwrap();
            for u in self.forward[&v].clone() {
                self.remove_edge(&v, &u);
                if self.backward[&u].is_empty() {
                    no_in_edges.push(u);
                }
            }
            result.push(v);
        }

        for (_, out) in &self.forward {
            if !out.is_empty() {
                return Err("Err".to_string())
            }
        }

        for (_, in_edges) in &self.backward {
            if !in_edges.is_empty() {
                return Err("Err".to_string())
            }
        }

        Ok(result)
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

    #[test]
    fn graph_sort_topologically_path() {
        let mut g = Graph::<u32>::default();        
        g.add_edge(0, 1);
        g.add_edge(1, 2);
        g.add_edge(2, 3);
        g.add_edge(3, 4);
        let g_clone = g.clone();
        let Ok(res) = g.sort_topologically() else {
            panic!("Should sort");
        };

        assert!(is_topological_graph_u32(g_clone, res));
    }

    fn is_topological_graph_u32(graph: Graph<u32>, sorted: Vec<u32>) -> bool {
        let mut visited = HashMap::new();
        for v in sorted {
            visited.insert(v, true);
            for u in &graph.backward[&v] {
                if !visited[u] {
                    return false
                }
            }
        }
        
        true
    }

    #[test]
    fn graph_sort_topologically_multiple_ways() {
        let mut g = Graph::<u32>::default();
        g.add_edge(5, 11);
        g.add_edge(11, 2);
        g.add_edge(7, 11);
        g.add_edge(7, 8);
        g.add_edge(8, 9);
        g.add_edge(11, 9);
        g.add_edge(3, 8);
        g.add_edge(11, 10);
        g.add_edge(3, 10);
        let g_clone = g.clone();
                let Ok(res) = g.sort_topologically() else {
            panic!("Should sort");
        };

        assert!(is_topological_graph_u32(g_clone, res));
    }

    #[test]
    fn graph_sort_topologically_fail_cycle() {
        let mut g = Graph::<u32>::default();
        g.add_edge(0, 1);
        g.add_edge(1, 2);
        g.add_edge(2, 3);
        g.add_edge(3, 4);
        g.add_edge(4, 0);
        if let Ok(_) = g.sort_topologically() {
            panic!("This should not sort")
        }
    }
}