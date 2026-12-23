use nbt::{Compound, DecodeOptions, EncodeOptions, Encoding, ErrorKind, List, Value};
use serde::{Deserialize, Serialize};

const MAX: usize = nbt::serde::RECURSION_LIMIT;
const CORE_MAX: usize = DecodeOptions::DEFAULT_MAX_DEPTH;
const WINDOWS_MAIN_THREAD_STACK: usize = 1 << 20;

#[derive(Serialize, Deserialize)]
struct Node {
    child: Option<Box<Node>>,
}

fn nested_compounds(depth: usize) -> Value {
    let mut map = Compound::new();
    for _ in 1..depth {
        let mut outer = Compound::new();
        outer.insert("child", map);
        map = outer;
    }
    Value::Compound(map)
}

fn nested_lists(depth: usize) -> Value {
    let mut list = List::Int(vec![0]);
    for _ in 1..depth {
        list = List::List(vec![list]);
    }
    Value::List(list)
}

fn on_stack<T: Send + 'static>(size: usize, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::Builder::new()
        .stack_size(size)
        .spawn(f)
        .unwrap()
        .join()
        .ok()
}

fn too_deep<T>(result: Result<T, nbt::Error>, max: usize) -> bool {
    result.err().is_some_and(
        |e| matches!(e.kind(), ErrorKind::MaxDepthExceeded { max: m, .. } if *m == max),
    )
}

#[test]
fn the_default_depth_fits_a_small_stack() {
    let compounds = nbt::to_vec(&nested_compounds(MAX), Encoding::LittleEndian).unwrap();
    let lists = nbt::to_vec(&nested_lists(MAX), Encoding::LittleEndian).unwrap();
    let ok = on_stack(WINDOWS_MAIN_THREAD_STACK, move || {
        let node: Node = nbt::serde::from_slice(&compounds, Encoding::LittleEndian).unwrap();
        let encoded = nbt::serde::to_vec(&node, Encoding::LittleEndian).unwrap();
        let tree = nbt::serde::to_value(&node).unwrap();
        let borrowed: Node = nbt::serde::from_value_ref(&tree).unwrap();
        let json: serde_json::Value = nbt::serde::from_value_ref(&tree).unwrap();
        assert!(!json.is_null());
        let back: Node = nbt::serde::from_value(tree).unwrap();
        let mut reader = encoded.as_slice();
        let read: Node = nbt::serde::from_reader(&mut reader, Encoding::LittleEndian).unwrap();
        for bytes in [&compounds, &lists] {
            let json: serde_json::Value =
                nbt::serde::from_slice(bytes, Encoding::LittleEndian).unwrap();
            assert!(!json.is_null());
        }
        [node, borrowed, back, read]
            .into_iter()
            .all(|n| n.child.is_some())
    });
    assert_eq!(ok, Some(true));
}

#[test]
fn the_default_depth_is_enforced() {
    let compounds = nbt::to_vec(&nested_compounds(MAX + 1), Encoding::LittleEndian).unwrap();
    let lists = nbt::to_vec(&nested_lists(MAX + 1), Encoding::LittleEndian).unwrap();
    let ok = on_stack(WINDOWS_MAIN_THREAD_STACK, move || {
        let node = nbt::serde::from_slice::<Node>(&compounds, Encoding::LittleEndian);
        let json = nbt::serde::from_slice::<serde_json::Value>(&lists, Encoding::LittleEndian);
        let value = nbt::serde::from_slice::<Value>(&lists, Encoding::LittleEndian);
        let tree = nbt::from_slice::<Value>(&compounds, Encoding::LittleEndian).unwrap();
        let encode = nbt::serde::to_vec(&tree, Encoding::LittleEndian);
        let to_value = nbt::serde::to_value(&tree);
        let from_value_ref = nbt::serde::from_value_ref::<Node>(&tree).map(drop);
        let from_value = nbt::serde::from_value::<Value>(tree);
        too_deep(node, MAX)
            && too_deep(json, MAX)
            && too_deep(value, MAX)
            && too_deep(encode, MAX)
            && too_deep(to_value, MAX)
            && too_deep(from_value, MAX)
            && too_deep(from_value_ref, MAX)
    });
    assert_eq!(ok, Some(true));
    #[cfg(feature = "snbt")]
    {
        let text = nbt::snbt::to_string(&nested_lists(MAX + 1)).unwrap();
        assert!(too_deep(nbt::serde::snbt::from_str::<Value>(&text), MAX));
        assert!(nbt::serde::snbt::to_string(&nested_lists(MAX + 1)).is_err());
    }
}

#[test]
fn default_options_behave_as_no_options() {
    let tree = nested_compounds(MAX + 1);
    let bytes = nbt::to_vec(&tree, Encoding::LittleEndian).unwrap();
    let ok = on_stack(WINDOWS_MAIN_THREAD_STACK, move || {
        let decode = DecodeOptions::new();
        let encode = EncodeOptions::new();
        too_deep(
            nbt::serde::from_slice_with::<Value>(&bytes, Encoding::LittleEndian, &decode),
            MAX,
        ) && too_deep(
            nbt::serde::from_slice_with::<Node>(&bytes, Encoding::LittleEndian, &decode),
            MAX,
        ) && too_deep(
            nbt::serde::to_vec_with(&tree, Encoding::LittleEndian, &encode),
            MAX,
        ) && too_deep(nbt::serde::to_value_with(&tree, &encode), MAX)
            && too_deep(nbt::serde::from_value_with::<Value>(tree, &decode), MAX)
    });
    assert_eq!(ok, Some(true));
}

#[test]
fn explicit_options_apply_exactly() {
    let options = DecodeOptions::new().with_max_depth(CORE_MAX);
    let bytes = nbt::to_vec(&nested_compounds(CORE_MAX), Encoding::LittleEndian).unwrap();
    let ok = on_stack(WINDOWS_MAIN_THREAD_STACK, move || {
        let value: Value =
            nbt::serde::from_slice_with(&bytes, Encoding::LittleEndian, &options).unwrap();
        let compound: Compound = nbt::serde::from_value_with(value, &options).unwrap();
        compound.len()
    });
    assert_eq!(ok, Some(1));

    let deep = EncodeOptions::new().with_max_depth(CORE_MAX + 1);
    let bytes = nbt::to_vec_with(
        &nested_compounds(CORE_MAX + 1),
        Encoding::LittleEndian,
        &deep,
    )
    .unwrap();
    let err = on_stack(8 << 20, move || {
        nbt::serde::from_slice_with::<Node>(&bytes, Encoding::LittleEndian, &options)
    });
    assert!(too_deep(err.unwrap(), CORE_MAX));
    let bytes = nbt::to_vec(&nested_compounds(CORE_MAX), Encoding::LittleEndian).unwrap();
    let ok = on_stack(8 << 20, move || {
        nbt::serde::from_slice_with::<Node>(&bytes, Encoding::LittleEndian, &options).is_ok()
    });
    assert_eq!(ok, Some(true));
}

thread_local! {
    static LOWEST: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}

fn mark() {
    let here = 0u8;
    let addr = std::ptr::addr_of!(here) as usize;
    LOWEST.set(LOWEST.get().min(addr));
}

struct Probe;

impl<'de> Deserialize<'de> for Probe {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        mark();
        i8::deserialize(d).map(|_| Probe)
    }
}

impl Serialize for Probe {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        mark();
        s.serialize_i8(0)
    }
}

#[derive(Serialize, Deserialize)]
struct Probed {
    p: Probe,
    child: Option<Box<Probed>>,
}

fn used(f: impl FnOnce()) -> usize {
    let top = 0u8;
    let top = std::ptr::addr_of!(top) as usize;
    LOWEST.set(usize::MAX);
    f();
    top - LOWEST.get()
}

#[test]
#[ignore = "measurement"]
fn stack_used() {
    let mut map = Compound::new();
    map.insert("p", 0i8);
    for _ in 1..MAX {
        let mut outer = Compound::new();
        outer.insert("p", 0i8);
        outer.insert("child", map);
        map = outer;
    }
    let bytes = nbt::to_vec(&map, Encoding::LittleEndian).unwrap();
    on_stack(64 << 20, move || {
        let mut node = None;
        let decode = used(|| {
            node = Some(nbt::serde::from_slice::<Probed>(&bytes, Encoding::LittleEndian).unwrap());
        });
        let node = node.unwrap();
        let encode = used(|| assert!(nbt::serde::to_vec(&node, Encoding::LittleEndian).is_ok()));
        let value = used(|| assert!(nbt::serde::to_value(&node).is_ok()));
        let tree = nbt::serde::to_value(&node).unwrap();
        let from_value = used(|| assert!(nbt::serde::from_value::<Probed>(tree).is_ok()));
        println!(
            "depth {MAX}: from_slice {} KiB, to_vec {} KiB, to_value {} KiB, from_value {} KiB",
            decode >> 10,
            encode >> 10,
            value >> 10,
            from_value >> 10,
        );
    });
}
