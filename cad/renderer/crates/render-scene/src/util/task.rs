//! Threads for work that falls apart into rows or items. The original uses TBB; here threads take the next piece until
//! nothing is left. The results never depend on the number of threads.

use std::sync::Mutex;

/// Calls `function(row, its numbers)` for every row of `data`, several rows at the same time. A thread takes
/// `rows_per_task` rows at once.
pub fn parallel_for_rows<T: Send>(
    data: &mut [T],
    row_size: usize,
    rows_per_task: usize,
    function: impl Fn(usize, &mut [T]) + Sync,
) {
    let tasks = Mutex::new(data.chunks_mut(row_size * rows_per_task).enumerate());
    let count = tasks.lock().unwrap().len();
    run_threads(count, || {
        loop {
            let Some((task, rows)) = tasks.lock().unwrap().next() else { return };
            for (i, row) in rows.chunks_mut(row_size).enumerate() {
                function(task * rows_per_task + i, row);
            }
        }
    });
}

/// Calls `function(i)` for `i` in `0..count` on several threads and gives the results in order.
pub fn parallel_map<R: Send>(count: usize, function: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let mut results: Vec<Option<R>> = Vec::new();
    results.resize_with(count, || None);
    parallel_for_rows(&mut results, 1, 1, |i, result| result[0] = Some(function(i)));
    results.into_iter().map(|r| r.expect("every item was calculated")).collect()
}

/// Runs `work` on as many threads as the computer has, but not on more than there are tasks.
fn run_threads(tasks: usize, work: impl Fn() + Sync) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(tasks);
    if threads <= 1 {
        work();
        return;
    }
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(&work);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_once() {
        for (rows, per_task) in [(0, 1), (1, 1), (7, 3), (64, 4), (100, 1)] {
            let mut data = vec![0usize; rows * 5];
            parallel_for_rows(&mut data, 5, per_task, |row, cells| cells.iter_mut().for_each(|c| *c += row + 1));
            assert!(data.iter().enumerate().all(|(i, c)| *c == i / 5 + 1));
        }
        assert_eq!(parallel_map(1000, |i| i * i), (0..1000).map(|i| i * i).collect::<Vec<_>>());
    }
}
