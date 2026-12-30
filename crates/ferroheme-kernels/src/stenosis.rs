use crate::{FNV_OFFSET, INF_DIST, fnv1a_64, read_u32_le, write_u32_le};

#[inline]
fn heap_push(heap: &mut Vec<u64>, entry: u64) {
    let mut idx = heap.len();
    heap.push(entry);
    while idx > 0 {
        let parent = (idx - 1) / 2;
        let pv = heap[parent];
        if pv <= entry {
            break;
        }
        heap[idx] = pv;
        heap[parent] = entry;
        idx = parent;
    }
}

#[inline]
fn heap_pop(heap: &mut Vec<u64>) -> u64 {
    let top = heap[0];
    let last_idx = heap.len() - 1;
    let last = heap[last_idx];
    heap.pop();
    if last_idx > 0 {
        heap[0] = last;
        let n = heap.len();
        let mut idx = 0usize;
        loop {
            let left = idx * 2 + 1;
            if left >= n {
                break;
            }
            let right = left + 1;
            let smallest = if right < n && heap[right] < heap[left] {
                right
            } else {
                left
            };
            if heap[idx] <= heap[smallest] {
                break;
            }
            heap.swap(idx, smallest);
            idx = smallest;
        }
    }
    top
}

/// Computes single-source shortest path distances across a directed weighted vascular graph
/// packed as 12-byte little-endian `(from: u32, to: u32, cost: u32)` edges.
pub fn stenosis_route(graph: &[u8], out_dist: &mut [u8], node_count: u32, src_node: u32) -> u64 {
    let n = node_count as usize;
    if n == 0 || out_dist.len() < n * 4 {
        return FNV_OFFSET;
    }

    let mut head = vec![INF_DIST; n];
    let mut dist = vec![INF_DIST; n];

    let edge_count = graph.len() / 12;
    let mut edge_next = Vec::with_capacity(edge_count);
    let mut edge_to = Vec::with_capacity(edge_count);
    let mut edge_cost = Vec::with_capacity(edge_count);

    for e in 0..edge_count {
        let base = e * 12;
        let from = read_u32_le(graph, base);
        let to = read_u32_le(graph, base + 4);
        let cost = read_u32_le(graph, base + 8);
        if from < node_count && to < node_count {
            let eid = edge_to.len() as u32;
            edge_next.push(head[from as usize]);
            edge_to.push(to);
            edge_cost.push(cost);
            head[from as usize] = eid;
        }
    }

    if src_node < node_count {
        let mut heap = Vec::with_capacity(edge_to.len() + 1);
        dist[src_node as usize] = 0;
        heap_push(&mut heap, u64::from(src_node));

        while !heap.is_empty() {
            let item = heap_pop(&mut heap);
            let d = (item >> 32) as u32;
            let u = (item & 0xFFFF_FFFF) as u32;
            if d == dist[u as usize] {
                let mut ei = head[u as usize];
                while ei != INF_DIST {
                    let eu = ei as usize;
                    let v = edge_to[eu];
                    let cand = u64::from(d) + u64::from(edge_cost[eu]);
                    let nd = if cand >= u64::from(INF_DIST) {
                        INF_DIST - 1
                    } else {
                        cand as u32
                    };
                    if nd < dist[v as usize] {
                        dist[v as usize] = nd;
                        heap_push(&mut heap, (u64::from(nd) << 32) | u64::from(v));
                    }
                    ei = edge_next[eu];
                }
            }
        }
    }

    for (i, &d) in dist.iter().enumerate() {
        write_u32_le(&mut out_dist[i * 4..i * 4 + 4], d);
    }
    fnv1a_64(&out_dist[..n * 4])
}
