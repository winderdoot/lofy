use std::collections::HashMap;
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
        self.forward.contains_key(v)
    }

    pub fn remove_vertex(&mut self, v: &T) {
        /* This allows us to unwrap and use [] indexing */
        if !self.has_vertex(v) {
            return;
        }

        for u in &self.forward[v] {
            self.backward
                .get_mut(u)
                .unwrap()
                .retain(|x| x != v);
        }

        for u in &self.backward[v] {
            self.forward
                .get_mut(u)
                .unwrap()
                .retain(|x| x != v);
        }
        
        self.forward.remove(v);
        self.backward.remove(v);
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

    // pub fn out_deg(&self, from: &T) -> usize {
    //     self.forward
    //         .get(from)
    //         .map(|out| out.len())
    //         .unwrap_or(0)
    // }

    // pub fn in_deg(&self, from: &T) -> usize {
    //     self.backward
    //         .get(from)
    //         .map(|out| out.len())
    //         .unwrap_or(0)
    // }

    /// Returns Ok(Vec<T>) if order found
    /// otherwise Err(Vec<T>) with a directed cycle. The cycle is an arbitrary
    /// rotation and does not repeat its first vertex; the implicit closing
    /// edge goes from the last vertex back to the first.
    pub fn sort_topologically(mut self) -> Result<Vec<T>, Vec<T>> {
        let mut result = Vec::new();
        let mut no_in_edges = Vec::new();
        let n = self.forward.keys().len();

        for (v, in_edges) in &self.backward {
            if in_edges.is_empty() {
                no_in_edges.push(v.clone());
            }
        }

        while let Some(v) = no_in_edges.pop() {
            for u in &self.forward[&v].clone() {
                self.remove_edge(&v, u);
                if self.backward[u].is_empty() {
                    no_in_edges.push(u.clone());
                }
            }
            result.push(v);
        }
        
        if result.len() != n {
            // Remaining vertices have incoming edges, so walking backwards
            // must eventually revisit a vertex.
            let mut v = self.backward.iter()
                .find(|(_, edges)| !edges.is_empty())
                .map(|(v, _)| v)
                .unwrap();
            let mut positions = HashMap::new();
            let mut path: Vec<&T> = Vec::new();

            loop {
                if let Some(start) = positions.insert(v, path.len()) {
                    return Err(path[start..].iter().rev().map(|v| (*v).clone()).collect());
                }
                path.push(v);
                v = &self.backward[v][0];
            }
        }

        Ok(result)
    }

    pub fn merge_vertices(&mut self, staying: &T, deleted: &T) {
        /* This allows us to work on non existing vertices
           Also allows unwraps. */
        self.add_vertex(staying.clone());
        self.add_vertex(deleted.clone());

        // copy out edges of 'deleted' to 'staying'
        let [s_out, d_out] = self.forward
            .get_disjoint_mut([staying, deleted])
            .map(|o| o.unwrap());

        for x in d_out {
            if !s_out.contains(x) && x != staying {
                s_out.push(x.clone());
                self.backward
                    .get_mut(x)
                    .unwrap()
                    .push(staying.clone());
            }
        }

        // copy in edges of 'deleted' to 'staying'
        let [s_in, d_in] = self.backward
            .get_disjoint_mut([staying, deleted])
            .map(|o| o.unwrap());

        for x in d_in {
            if !s_in.contains(x) && x != staying {
                s_in.push(x.clone());
                self.forward
                    .get_mut(x)
                    .unwrap()
                    .push(staying.clone());
            }
        }

        self.remove_vertex(deleted);        
    }

    /// Find a cycle with DFS search.
    /// Returns `Some(cycle)` if found, `None` otherwise.
    /// The returned `Vec` of vertices does not repeat the first vertex
    pub fn find_cycle(&self) -> Option<Vec<T>> {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum VisitState {
            Visiting,
            Visited,
        }

        fn dfs<'a, T: PartialEq + Eq + Hash + Clone>(
            graph: &'a Graph<T>,
            start: &'a T,
            states: &mut HashMap<&'a T, VisitState>,
        ) -> Option<Vec<T>> {
            let mut from = HashMap::<&'a T, &'a T>::new();
            let mut stack = Vec::with_capacity(graph.forward.len());
            /* (vertex, exiting) */
            stack.push((start, false));

            while let Some((v, exiting)) = stack.pop() {
                /* If we are exiting the vertex (it's subtree has been explored)
                 * mark it as visited so that reaching it again does not count as a cycle */
                if exiting {
                    states.insert(v, VisitState::Visited);
                    continue;
                }
                /* A vertex could be pushed onto the stack multiple times
                 * so we check if we already visited it in this subtree. */
                if states.contains_key(v) {
                    continue;
                }

                states.insert(v, VisitState::Visiting);
                stack.push((v, true));

                /* Every vertex in the graph has a forward key */
                for u in &graph.forward[v] {
                    match states.get(u) {
                        Some(VisitState::Visiting) => {
                            let mut cycle = Vec::new();
                            let mut cur = v;
                            while cur != u {
                                cycle.push(cur.clone());
                                cur = from[cur];
                            }
                            cycle.push(u.clone());
                            cycle.reverse();
                            return Some(cycle);
                        }
                        Some(VisitState::Visited) => {}
                        None => {
                            from.insert(u, v);
                            stack.push((u, false));
                        }
                    }
                }
            }

            None
        }

        let mut states = HashMap::new();

        for v in self.forward.keys() {
            if !states.contains_key(v) {
                if let Some(cycle) = dfs(self, v, &mut states) {
                    return Some(cycle);
                }
            }
        }

        None
    }
}

#[cfg(test)]
mod test {
    use super::*;
    fn has_edge<T: PartialEq + Eq + Hash + Clone>(graph: &Graph<T>, from: &T, to: &T) -> bool {
        let Some(neighbors) = graph.forward.get(from) else {
            return false;
        };
        neighbors.contains(to)
    }

    fn out_deg<T: PartialEq + Eq + Hash + Clone>(graph: &Graph<T>, from: &T) -> usize {
        graph.forward
            .get(from)
            .map(|out| out.len())
            .unwrap_or(0)
    }

    fn in_deg<T: PartialEq + Eq + Hash + Clone>(graph: &Graph<T>, from: &T) -> usize {
        graph.backward
            .get(from)
            .map(|out| out.len())
            .unwrap_or(0)
    }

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
        assert!(has_edge(&g, &12, &0));
        assert_eq!(has_edge(&g, &0, &12), false);
    }

    #[test]
    fn graph_remove_edge() {
        let mut g = Graph::<u32>::default();
        g.add_edge(12, 0);

        assert!(has_edge(&g, &12, &0));
        assert_eq!(has_edge(&g, &0, &12), false);

        g.remove_edge(&12, &0);

        assert!(!has_edge(&g, &12, &0));
        assert_eq!(has_edge(&g, &0, &12), false);
    }

    #[test]
    fn graph_out_deg() {
        let mut g = Graph::<u32>::default();
        g.add_edge(12, 0);

        assert_eq!(out_deg(&g, &12), 1);
        assert_eq!(out_deg(&g, &0), 0);

        g.remove_edge(&12, &0);

        assert_eq!(out_deg(&g, &12), 0);
        assert_eq!(out_deg(&g, &0), 0);
    }

    #[test]
    fn graph_in_deg() {
        let mut g = Graph::<u32>::default();
        g.add_edge(12, 0);

        assert_eq!(in_deg(&g, &12), 0);
        assert_eq!(in_deg(&g, &0), 1);

        g.remove_edge(&12, &0);

        assert_eq!(in_deg(&g, &12), 0);
        assert_eq!(in_deg(&g, &0), 0);
    }

    // helper function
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
    fn graph_sort_topologically_returns_cycle() {
        let mut g = Graph::<u32>::default();
        g.add_edge(0, 1);
        g.add_edge(1, 2);
        g.add_edge(2, 3);
        g.add_edge(3, 4);
        g.add_edge(4, 0);
        let Err(cycle) = g.sort_topologically() else {
            panic!("This should not sort")
        };

        let n = 5;
        let start = cycle.iter().position(|x| *x == 0).unwrap();
        for i in 0..n {
            let ind = (start + i) % n;
            assert_eq!(cycle[ind], i as u32);
        }
    }

    #[test]
    fn graph_sort_topologically_star_with_cycle() {
        let mut g = Graph::<u32>::default();
        g.add_edge(0, 1);
        g.add_edge(0, 2);
        g.add_edge(0, 3);
        g.add_edge(0, 4);
        g.add_edge(0, 5);
        g.add_edge(5, 0);
        
        let Err(cycle) = g.sort_topologically() else {
            panic!("This should not sort")
        };
        assert!(cycle == vec![0, 5] || cycle == vec![5, 0]);
    }

    #[test]
    fn graph_sort_topologically_self_loop() {
        let mut g = Graph::<u32>::default();
        g.add_edge(7, 7);
        let Err(cycle) = g.sort_topologically() else {
            panic!("This should not sort")
        };
        assert_eq!(cycle, vec![7]);
    }

    // helper function for testing cycle output as order of vertices is unknown
    fn is_directed_cycle(graph: &Graph<u32>, cycle: &[u32]) -> bool {
        let n = cycle.len();
        if n == 0 {
            return false;
        }

        let mut seen = HashMap::new();
        for v in cycle {
            if seen.insert(v, true).is_some() {
                return false;
            }
        }

        (0..n).all(|i| has_edge(graph, &cycle[i], &cycle[(i + 1) % n]))
    }

    #[test]
    fn graph_sort_topologically_path_into_cycle() {
        let mut g = Graph::<u32>::default();
        g.add_edge(0, 1);
        g.add_edge(1, 2);
        g.add_edge(2, 3);
        g.add_edge(3, 2);
        let g_clone = g.clone();
        let Err(cycle) = g.sort_topologically() else {
            panic!("This should not sort")
        };
        assert_eq!(cycle.len(), 2);
        assert!(is_directed_cycle(&g_clone, &cycle));
    }

    #[test]
    fn graph_sort_topologically_disconnected_cycle() {
        let mut g = Graph::<u32>::default();
        g.add_edge(0, 1);
        g.add_edge(1, 2);
        g.add_vertex(10);
        g.add_edge(20, 21);
        g.add_edge(21, 22);
        g.add_edge(22, 20);
        let g_clone = g.clone();
        let Err(cycle) = g.sort_topologically() else {
            panic!("This should not sort")
        };
        assert_eq!(cycle.len(), 3);
        assert!(is_directed_cycle(&g_clone, &cycle));
    }

    #[test]
    fn graph_sort_topologically_empty() {
        let g = Graph::<u32>::default();
        assert_eq!(g.sort_topologically(), Ok(vec![]));
    }

    #[test]
    fn graph_sort_topologically_long_cycle() {
        let n = 50_000u32;
        let mut g = Graph::<u32>::default();
        for i in 0..n {
            g.add_edge(i, (i + 1) % n);
        }
        let g_clone = g.clone();
        let Err(cycle) = g.sort_topologically() else {
            panic!("This should not sort")
        };
        assert_eq!(cycle.len(), n as usize);
        assert!(is_directed_cycle(&g_clone, &cycle));
    }

    #[test]
    fn graph_sort_topologically_lasso_cycle() {
        let mut g = Graph::<u32>::default();
        g.add_edge(0, 1);
        g.add_edge(1, 2);
        g.add_edge(2, 3);
        g.add_edge(3, 4);
        g.add_edge(4, 5);
        g.add_edge(5, 4);
        
        let Err(cycle) = g.sort_topologically() else {
            panic!("This should not sort")
        };

        assert!(cycle == vec![4, 5] || cycle == vec![5, 4]);
    }

    #[test]
    fn graph_merge_vertices() {
        let mut g = Graph::<u32>::default();
        g.add_edge(1, 2);
        g.add_edge(2, 3);
        g.add_edge(2, 5);
        g.add_edge(3, 2);
        g.add_edge(3, 4);
        g.add_edge(3, 5);
        g.add_edge(4, 5);
        g.add_edge(6, 2);
        g.add_edge(7, 2);
        g.add_edge(8, 3);
        g.merge_vertices(&2, &3);
        assert!(!g.has_vertex(&3));
        
        g.forward.get_mut(&1).unwrap().sort();
        g.forward.get_mut(&2).unwrap().sort();
        g.forward.get_mut(&4).unwrap().sort();
        g.forward.get_mut(&5).unwrap().sort();
        g.forward.get_mut(&6).unwrap().sort();
        g.forward.get_mut(&7).unwrap().sort();
        g.forward.get_mut(&8).unwrap().sort();
        assert_eq!(g.forward[&1], vec![2]);
        assert_eq!(g.forward[&2], vec![4, 5]);
        assert_eq!(g.forward[&4], vec![5]);
        assert_eq!(g.forward[&5], vec![]);
        assert_eq!(g.forward[&6], vec![2]);
        assert_eq!(g.forward[&7], vec![2]);
        assert_eq!(g.forward[&8], vec![2]);

        g.backward.get_mut(&1).unwrap().sort();
        g.backward.get_mut(&2).unwrap().sort();
        g.backward.get_mut(&4).unwrap().sort();
        g.backward.get_mut(&5).unwrap().sort();
        g.backward.get_mut(&6).unwrap().sort();
        g.backward.get_mut(&7).unwrap().sort();
        g.backward.get_mut(&8).unwrap().sort();
        assert_eq!(g.backward[&1], vec![]);
        assert_eq!(g.backward[&2], vec![1, 6, 7, 8]);
        assert_eq!(g.backward[&4], vec![2]);
        assert_eq!(g.backward[&5], vec![2, 4]);
        assert_eq!(g.backward[&6], vec![]);
        assert_eq!(g.backward[&7], vec![]);
        assert_eq!(g.backward[&8], vec![]);
    }

    #[test]
    fn find_cycle_empty_and_dag() {
        let empty = Graph::<u32>::new();
        assert_eq!(empty.find_cycle(), None);

        let mut dag = Graph::<u32>::new();
        dag.add_edge(1, 2);
        dag.add_edge(1, 3);
        dag.add_edge(2, 4);
        dag.add_edge(3, 4);
        assert_eq!(dag.find_cycle(), None);
        // Non-destructive: graph remains intact
        assert!(dag.has_edge(&1, &2));
        assert!(dag.has_edge(&3, &4));
    }

    #[test]
    fn find_cycle_self_loop() {
        let mut g = Graph::<u32>::new();
        g.add_edge(1, 1);
        assert_eq!(g.find_cycle(), Some(vec![1]));
    }

    #[test]
    fn find_cycle_with_tail() {
        let mut g = Graph::<u32>::new();
        g.add_edge(1, 2);
        g.add_edge(2, 3);
        g.add_edge(3, 4);
        g.add_edge(4, 2);
        let cycle = g.find_cycle().expect("cycle should be detected");
        assert_eq!(cycle.len(), 3);
        assert!(!cycle.contains(&1));
        for i in 0..cycle.len() {
            let next = &cycle[(i + 1) % cycle.len()];
            assert!(g.has_edge(&cycle[i], next));
        }
    }
}
