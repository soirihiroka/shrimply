use nori_signals::Runtime;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[test]
fn memo_branches_settle_before_views_and_stop_on_unmount() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let wakes = Arc::new(AtomicUsize::new(0));
    let runtime = Runtime::new({
        let wakes = wakes.clone();
        move || {
            wakes.fetch_add(1, Ordering::Relaxed);
        }
    });
    let mut scope = runtime.scope();
    let (source, set) = runtime.create_signal(0);
    let (other, set_other) = runtime.create_signal(0);
    let (which, select) = runtime.create_signal(true);
    let value = runtime.create_memo(move || {
        if which.get() {
            source.get()
        } else {
            other.get()
        }
    });
    let even = runtime.create_memo({
        let value = value.clone();
        move || value.get() % 2 == 0
    });
    let events = Rc::new(RefCell::new(vec![]));
    scope.effect(move || (value.get(), even.get()), {
        let events = events.clone();
        move |&v| events.borrow_mut().push(v)
    });
    let cleaned = Rc::new(Cell::new(false));
    scope.on_cleanup({
        let cleaned = cleaned.clone();
        move || cleaned.set(true)
    });
    set.set(2);
    set.update(|n| n + 1);
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    runtime.flush();
    select.set(false);
    set_other.set(4);
    runtime.flush();
    set.set(5);
    runtime.flush();
    set_other.set(7);
    drop(scope);
    runtime.flush();
    assert!(cleaned.get());
    assert_eq!(*events.borrow(), [(3, false), (4, true)]);
}

#[test]
fn unrelated_changes_do_not_invalidate_a_mounted_section() {
    let runtime = Runtime::new(|| {});
    let (tools, set_tools) = runtime.create_signal((0, 0));
    let selection = runtime.create_memo(move || tools.get().1);
    let dirty = Rc::new(Cell::new(0));
    let view = runtime.create_reaction({
        let dirty = dirty.clone();
        move || dirty.set(dirty.get() + 1)
    });
    view.track(|| selection.get());
    set_tools.set((1, 0));
    runtime.flush();
    assert_eq!(dirty.get(), 0);
    set_tools.set((2, 1));
    runtime.flush();
    set_tools.set((2, 2));
    runtime.flush();
    assert_eq!(dirty.get(), 1);
    assert_eq!(view.track(|| selection.get()), 2);
    set_tools.set((2, 3));
    runtime.flush();
    assert_eq!(dirty.get(), 2);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn asynchronous_loads_settle_on_flush_and_ignore_replaced_or_unmounted_work() {
    use std::{sync::mpsc, time::Duration};
    let runtime = Runtime::new(|| {});
    let (notify, wakes) = mpsc::channel();
    let flush = || {
        wakes.recv_timeout(Duration::from_secs(5)).unwrap();
        runtime.flush();
    };
    let mut data = runtime.resource(
        move || {
            let _ = notify.send(());
        },
        || 1,
    );
    let value = data.read();
    assert_eq!(value.get(), None);
    flush();
    assert_eq!(value.get(), Some(1));
    let (resume, wait) = mpsc::channel();
    data.reload(move || wait.recv().unwrap());
    assert_eq!(value.get(), Some(1));
    data.reload(|| 3);
    let _ = resume.send(2);
    flush();
    assert_eq!(value.get(), Some(3));
    runtime.flush();
    assert_eq!(value.get(), Some(3));
    data.reload(|| 4);
    drop(data);
    runtime.flush();
    assert_eq!(value.get(), Some(3));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn task_moves_results_once_after_the_ui_flush() {
    use std::{sync::mpsc, time::Duration};
    struct Document(String);
    let runtime = Runtime::new(|| {});
    let (wake, receiver) = mpsc::channel();
    let task = runtime.task(
        move || wake.send(()).unwrap(),
        || Document("revision".into()),
    );
    receiver.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(task.try_take().is_none());
    runtime.flush();
    assert_eq!(task.try_take().unwrap().0, "revision");
    assert!(task.try_take().is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn local_future_wakes_once_and_cancels_with_its_scope() {
    use std::sync::mpsc;
    use std::task::Poll;
    let (notify, events) = mpsc::channel();
    let runtime = Runtime::new(move || notify.send(()).unwrap());
    let polls = Rc::new(Cell::new(0));
    let waker = Rc::new(RefCell::new(None));
    let mut scope = runtime.scope();
    let resource = Rc::new(());
    let alive = Rc::downgrade(&resource);
    let observed = polls.clone();
    let captured = waker.clone();
    scope.spawn_local(std::future::poll_fn(move |cx| {
        let _keep_alive = &resource;
        observed.set(observed.get() + 1);
        captured.replace(Some(cx.waker().clone()));
        Poll::Pending
    }));
    assert_eq!(polls.get(), 0);
    assert_eq!(events.try_iter().count(), 1);
    runtime.flush();
    runtime.flush();
    assert_eq!(polls.get(), 1);
    let wake = waker.take().unwrap();
    std::thread::spawn(move || {
        wake.wake_by_ref();
        wake.wake();
    })
    .join()
    .unwrap();
    assert_eq!(events.try_iter().count(), 1);
    runtime.flush();
    assert_eq!(polls.get(), 2);
    drop(scope);
    assert!(alive.upgrade().is_none());
    waker.take().unwrap().wake();
    runtime.flush();
    assert_eq!(polls.get(), 2);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn async_action_yields_to_the_loop_and_can_be_restarted() {
    let runtime = Runtime::new(|| {});
    let action = runtime.action();
    let (count, set) = runtime.create_signal(0);
    assert!(action.run(std::future::poll_fn(|cx| {
        cx.waker().wake_by_ref();
        std::task::Poll::Pending
    })));
    assert!(!action.run(async { panic!("duplicate activation") }));
    runtime.flush();
    assert!(action.pending());
    action.cancel();
    assert!(action.run(async move { set.update(|n| n + 1) }));
    runtime.flush();
    assert_eq!(count.get(), 1);
    assert!(!action.pending());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_final_self_wake_does_not_mask_the_next_task() {
    let (tx, rx) = std::sync::mpsc::channel();
    let runtime = Runtime::new(move || tx.send(()).unwrap());
    let first = runtime.spawn_local(std::future::poll_fn(|cx| {
        cx.waker().wake_by_ref();
        std::task::Poll::Ready(())
    }));
    rx.try_recv().unwrap();
    runtime.flush();
    rx.try_recv().unwrap();
    runtime.flush();
    let next = runtime.spawn_local(async {});
    rx.try_recv().unwrap();
    runtime.flush();
    assert!(first.is_finished() && next.is_finished());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_action_can_replace_itself_without_clearing_the_new_busy_state() {
    let runtime = Runtime::new(|| {});
    let action = Rc::new(runtime.action());
    let weak = Rc::downgrade(&action);
    action.run(async move {
        let action = weak.upgrade().unwrap();
        action.cancel();
        assert!(action.run(std::future::pending()));
    });
    runtime.flush();
    runtime.flush();
    assert!(action.pending());
    action.cancel();
    runtime.flush();
    assert!(!action.pending());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn blocking_work_resumes_on_the_ui_thread_with_one_wake_per_turn() {
    use std::{sync::mpsc, thread, time::Duration};

    let (notify, events) = mpsc::channel();
    let runtime = Runtime::new(move || notify.send(()).unwrap());
    let main = thread::current().id();
    let (resume, wait) = mpsc::channel();
    let (value, set) = runtime.create_signal(0);
    let action = runtime.action();
    action.run(async move {
        let result = nori_signals::run_blocking(move || {
            assert_ne!(thread::current().id(), main);
            wait.recv_timeout(Duration::from_secs(5)).unwrap()
        })
        .await;
        assert_eq!(thread::current().id(), main);
        set.set(result);
    });
    let flush = || {
        events.recv_timeout(Duration::from_secs(5)).unwrap();
        runtime.flush();
    };
    flush();
    assert!(action.pending());
    assert_eq!(value.get(), 0);
    assert!(events.try_recv().is_err());
    resume.send(42).unwrap();
    flush();
    assert_eq!(value.get(), 42);
    assert!(!action.pending());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn local_resources_preserve_settled_state_and_cancel_stale_requests() {
    let runtime = Runtime::new(|| {});
    let mut request = runtime.resource_async(async { Rc::new(1) });
    let read = request.read();
    assert_eq!(read.get(), None);
    runtime.flush();
    assert_eq!(read.get().as_deref(), Some(&1));

    let (send, receive) = async_channel::bounded(1);
    request.reload_async(async move { receive.recv().await.unwrap() });
    runtime.flush();
    assert_eq!(read.get().as_deref(), Some(&1));
    send.try_send(Rc::new(2)).unwrap();
    request.reload_async(async { Rc::new(3) });
    runtime.flush();
    assert_eq!(read.get().as_deref(), Some(&3));

    let mut scope = runtime.scope();
    let abandoned = scope.resource_async(async { 4 });
    drop(scope);
    let message = runtime.task_async(async { Rc::new(Cell::new(5)) });
    runtime.flush();
    assert_eq!(abandoned.get(), None);
    assert_eq!(message.try_take().unwrap().get(), 5);
    assert!(message.try_take().is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn queued_actions_preserve_order_coalesce_repeats_and_cancel_with_the_owner() {
    let runtime = Runtime::new(|| {});
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (tx, rx) = async_channel::unbounded();
    let submit = runtime.queued_action({
        let seen = seen.clone();
        async move |request: u32| {
            seen.borrow_mut().push(request);
            rx.recv().await.unwrap();
        }
    });
    submit(1);
    submit(1);
    runtime.flush();
    submit(2);
    submit(2);
    submit(1);
    assert_eq!(*seen.borrow(), [1]);
    tx.try_send(()).unwrap();
    runtime.flush();
    assert_eq!(*seen.borrow(), [1, 2]);
    tx.try_send(()).unwrap();
    tx.try_send(()).unwrap();
    runtime.flush();
    assert_eq!(*seen.borrow(), [1, 2, 1]);
    submit(3);
    submit(4);
    runtime.flush();
    drop(submit);
    assert!(tx.is_closed());
    runtime.flush();
    assert_eq!(*seen.borrow(), [1, 2, 1, 3]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn queued_edits_move_payloads_and_do_not_merge_identical_gestures() {
    struct Edit(Option<u32>, u32);
    let runtime = Runtime::new(|| {});
    let seen = Rc::new(RefCell::new(Vec::new()));
    let submit = runtime.queued_action_by(|edit: &Edit| edit.0, {
        let seen = seen.clone();
        async move |edit: Edit| seen.borrow_mut().push(edit.1)
    });
    submit(Edit(Some(1), 1));
    submit(Edit(Some(1), 2));
    submit(Edit(None, 3));
    submit(Edit(None, 3));
    submit(Edit(Some(1), 4));
    runtime.flush();
    assert_eq!(*seen.borrow(), [1, 3, 3, 4]);
}
