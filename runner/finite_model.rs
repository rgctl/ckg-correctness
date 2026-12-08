use super::reachability::{Assessment, CandidateGraph};

// Boolean matrix closure is independent of the reference model's graph traversal.
fn closure(mut edges: u16) -> u16 {
    for i in 0..3 {
        edges |= 1 << (3 * i + i);
    }
    for via in 0..3 {
        for from in 0..3 {
            for to in 0..3 {
                if edges & (1 << (3 * from + via)) != 0 && edges & (1 << (3 * via + to)) != 0 {
                    edges |= 1 << (3 * from + to);
                }
            }
        }
    }
    edges
}

#[test]
fn three_body_relations_preserve_every_admitted_execution_path() {
    let labels = ["x", "y", "z"];
    let closures: Vec<_> = (0..512).map(closure).collect();
    for edges in 0u16..512 {
        let mut graph = CandidateGraph::default();
        graph.nodes.extend(labels.map(str::to_owned));
        for (i, from) in labels.iter().enumerate() {
            for (j, to) in labels.iter().enumerate() {
                if edges & (1 << (3 * i + j)) != 0 {
                    graph.add_edge(from, to);
                }
            }
        }
        let paths = closures[edges as usize];
        for mask in 0..8 {
            let roots: Vec<_> = (0..3).filter(|i| mask & (1 << i) != 0).collect();
            let names: Vec<_> = roots.iter().map(|&i| labels[i]).collect();
            for (j, target) in labels.iter().enumerate() {
                let expected = if roots.iter().any(|i| paths & (1 << (3 * i + j)) != 0) {
                    Assessment::Candidate
                } else {
                    Assessment::ExcludedUnderPremises
                };
                assert_eq!(graph.assess_roots(&names, target, true), expected);
            }
        }
        for (steps, runtime_paths) in closures.iter().enumerate() {
            if steps as u16 & !paths == 0 {
                assert_eq!(runtime_paths & !paths, 0, "graph={edges} steps={steps}");
            }
        }
    }
}
