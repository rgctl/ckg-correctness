//! Exhaustive bounded finite-model verification of the core reachability proof
//! rules (`S1`–`S5`, `T1`–`T2`) in `spec/reachability/proofs/runtime-reachability.md`.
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

fn graph_from_mask(edges: u16, labels: &[&str; 3], boundary_mask: u8) -> CandidateGraph {
    let mut graph = CandidateGraph::default();
    for (i, &label) in labels.iter().enumerate() {
        if boundary_mask & (1 << i) != 0 {
            graph.nodes.insert(label.to_string());
        }
    }
    for (i, &from) in labels.iter().enumerate() {
        if boundary_mask & (1 << i) == 0 {
            continue;
        }
        for (j, &to) in labels.iter().enumerate() {
            if boundary_mask & (1 << j) == 0 {
                continue;
            }
            if edges & (1 << (3 * i + j)) != 0 {
                graph.add_edge(from, to);
            }
        }
    }
    graph
}

fn restrict_edges(edges: u16, boundary_mask: u8) -> u16 {
    let mut out = 0u16;
    for i in 0..3 {
        if boundary_mask & (1 << i) == 0 {
            continue;
        }
        for j in 0..3 {
            if boundary_mask & (1 << j) == 0 {
                continue;
            }
            let bit = 1u16 << (3 * i + j);
            if edges & bit != 0 {
                out |= bit;
            }
        }
    }
    out
}

#[test]
fn three_body_relations_preserve_every_admitted_execution_path() {
    let labels = ["x", "y", "z"];
    let closures: Vec<_> = (0..512).map(closure).collect();
    for edges in 0u16..512 {
        let graph = graph_from_mask(edges, &labels, 0b111);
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

/// Exhaustively verifies `S1`–`S2` (boundary restriction before transitive closure):
/// for all 512 3-node graphs and all 8 boundary subsets B ⊆ {x, y, z}, restricting
/// steps to B × B preserves every admitted in-boundary path and widening B is monotonic.
#[test]
fn boundary_restriction_preserves_admitted_paths_s1_s2() {
    let labels = ["x", "y", "z"];
    for edges in 0u16..512 {
        for b1 in 1u8..8 {
            let g1 = graph_from_mask(edges, &labels, b1);
            let restricted = restrict_edges(edges, b1);
            let expected_reach = closure(restricted);
            for (i, &from) in labels.iter().enumerate() {
                if b1 & (1 << i) == 0 {
                    continue;
                }
                let actual = g1.reachable(from);
                for (j, &to) in labels.iter().enumerate() {
                    if b1 & (1 << j) == 0 {
                        assert!(!actual.contains(to));
                        continue;
                    }
                    let should_reach = expected_reach & (1 << (3 * i + j)) != 0;
                    assert_eq!(
                        actual.contains(to),
                        should_reach,
                        "edges={edges} b1={b1} {from}->{to}"
                    );
                }
            }
            // Monotonicity under widening B1 ⊆ B2.
            for b2 in 1u8..8 {
                if b1 & !b2 != 0 {
                    continue;
                }
                let g2 = graph_from_mask(edges, &labels, b2);
                for (i, &from) in labels.iter().enumerate() {
                    if b1 & (1 << i) == 0 {
                        continue;
                    }
                    for reached in g1.reachable(from) {
                        assert!(
                            g2.reachable(from).contains(&reached),
                            "widening B1={b1} to B2={b2} lost path {from}->{reached}"
                        );
                    }
                }
            }
        }
    }
}

/// Exhaustively verifies `S4`–`S5` (`Unknown` monotonicity under unmet premises or
/// absent endpoints): dropping `complete` or omitting any root/target can never
/// fabricate `ExcludedUnderPremises`.
#[test]
fn unknown_monotonicity_under_missing_premises_or_absent_endpoints_s4_s5() {
    let labels = ["x", "y", "z"];
    for edges in 0u16..512 {
        let graph = graph_from_mask(edges, &labels, 0b111);
        for mask in 0..8 {
            let roots: Vec<&str> = (0..3)
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| labels[i])
                .collect();
            for &target in &labels {
                let with_premises = graph.assess_roots(&roots, target, true);
                let without_premises = graph.assess_roots(&roots, target, false);
                match (with_premises, without_premises) {
                    (Assessment::Candidate, Assessment::Candidate) => {}
                    (Assessment::ExcludedUnderPremises, Assessment::Unknown) => {}
                    (a, b) => panic!("invalid premise downgrade: ({a:?}, {b:?})"),
                }
                // Adding an absent root must never produce ExcludedUnderPremises even if complete=true.
                let mut roots_with_absent = roots.clone();
                roots_with_absent.push("absent_root");
                let absent_root_verdict = graph.assess_roots(&roots_with_absent, target, true);
                assert_ne!(absent_root_verdict, Assessment::ExcludedUnderPremises);
            }
            // Absent target must always yield Unknown even when complete=true.
            assert_eq!(
                graph.assess_roots(&roots, "absent_target", true),
                Assessment::Unknown
            );
        }
    }
}

/// Exhaustively verifies `T1` (premise-gated exclusion & single-edge deletion):
/// deleting any edge (u, v) leaves `assess(s, t, false)` conservative (`Unknown`, never
/// false `ExcludedUnderPremises`) whenever the path is broken, and only breaks reachability
/// when no alternative witness path remains.
#[test]
fn premise_gated_exclusion_and_edge_deletion_t1() {
    let labels = ["x", "y", "z"];
    for edges in 0u16..512 {
        let base = graph_from_mask(edges, &labels, 0b111);
        for u in 0..3 {
            for v in 0..3 {
                let bit = 1u16 << (3 * u + v);
                if edges & bit == 0 {
                    continue;
                }
                let mut mutated = graph_from_mask(edges, &labels, 0b111);
                assert!(mutated.remove_edge(labels[u], labels[v]));
                let expected_mutated = closure(edges & !bit);
                for (s, &from) in labels.iter().enumerate() {
                    for (t, &to) in labels.iter().enumerate() {
                        let still_reaches = expected_mutated & (1 << (3 * s + t)) != 0;
                        assert_eq!(mutated.reachable(from).contains(to), still_reaches);
                        if base.reachable(from).contains(to) && !still_reaches {
                            assert_eq!(mutated.assess(from, to, false), Assessment::Unknown);
                        }
                    }
                }
            }
        }
    }
}

/// Exhaustively verifies `T2` (multi-configuration / build-family isolation):
/// two configurations over the same logical symbols have zero cross-configuration leakage,
/// while their build-family union conservatively preserves every path of both configurations.
#[test]
fn multi_configuration_isolation_and_union_soundness_t2() {
    let labels = ["x", "y", "z"];
    // Enumerate all 64 loopless 3-node configurations × 64 loopless 3-node configurations = 4,096 pairs.
    let loopless: Vec<u16> = (0u16..512)
        .filter(|m| m & ((1 << 0) | (1 << 4) | (1 << 8)) == 0)
        .collect();
    assert_eq!(loopless.len(), 64);

    for &m1 in &loopless {
        let g1 = graph_from_mask(m1, &labels, 0b111);
        for &m2 in &loopless {
            let g2 = graph_from_mask(m2, &labels, 0b111);
            let union = graph_from_mask(m1 | m2, &labels, 0b111);
            let c1 = closure(m1);
            let c2 = closure(m2);
            for (i, &from) in labels.iter().enumerate() {
                for (j, &to) in labels.iter().enumerate() {
                    let r1 = c1 & (1 << (3 * i + j)) != 0;
                    let r2 = c2 & (1 << (3 * i + j)) != 0;
                    // Strict per-config isolation (no cross-config leakage).
                    assert_eq!(
                        g1.assess(from, to, true),
                        if r1 {
                            Assessment::Candidate
                        } else {
                            Assessment::ExcludedUnderPremises
                        }
                    );
                    assert_eq!(
                        g2.assess(from, to, true),
                        if r2 {
                            Assessment::Candidate
                        } else {
                            Assessment::ExcludedUnderPremises
                        }
                    );
                    // Build-family union soundness: every path in G1 or G2 is preserved in G1 ∪ G2.
                    if r1 || r2 {
                        assert_eq!(union.assess(from, to, true), Assessment::Candidate);
                    }
                }
            }
        }
    }
}
