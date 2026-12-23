use std::slice;

use crate::split::{Container, Nested, Split};
use crate::{Compound, Key, List, Value, compound};

impl Clone for Value {
    fn clone(&self) -> Value {
        match self.split() {
            Split::Leaf(leaf) => leaf.to_value(),
            Split::Container(Container::List(list)) => Value::List(list.clone()),
            Split::Container(Container::Compound(map)) => Value::Compound(map.clone()),
        }
    }
}

impl Clone for List {
    fn clone(&self) -> List {
        match self.split() {
            Split::Leaf(leaf) => leaf.to_list(),
            Split::Container(items) => {
                let mut root = ListCloning::new(items);
                walk(&mut root);
                root.finish()
            }
        }
    }
}

impl Clone for Compound {
    fn clone(&self) -> Compound {
        if self.values().all(is_leaf) {
            return self.clone_leaves();
        }
        let mut root = CompoundCloning::new(self);
        walk(&mut root);
        root.out
    }
}

fn is_leaf(value: &Value) -> bool {
    value.as_container().is_none()
}

type Cloning<'a> = Container<ListCloning<'a>, CompoundCloning<'a>>;

trait Parent<'a> {
    fn next_child(&mut self) -> Option<Cloning<'a>>;

    fn push(&mut self, child: Container<List, Compound>);
}

struct CompoundCloning<'a> {
    source: compound::Iter<'a>,
    out: Compound,
    key: Key,
}

impl<'a> CompoundCloning<'a> {
    fn new(map: &'a Compound) -> Self {
        CompoundCloning {
            source: map.iter(),
            out: Compound::with_capacity(map.len()),
            key: Key::default(),
        }
    }
}

impl<'a> Parent<'a> for CompoundCloning<'a> {
    fn next_child(&mut self) -> Option<Cloning<'a>> {
        loop {
            let (key, value) = self.source.next()?;
            let child = match value.split() {
                Split::Leaf(leaf) => leaf.to_value(),
                Split::Container(Container::List(list)) => match list.split() {
                    Split::Leaf(leaf) => Value::List(leaf.to_list()),
                    Split::Container(items) => {
                        self.key.clone_from(key);
                        return Some(Container::List(ListCloning::new(items)));
                    }
                },
                Split::Container(Container::Compound(map)) if map.values().all(is_leaf) => {
                    Value::Compound(map.clone_leaves())
                }
                Split::Container(Container::Compound(map)) => {
                    self.key.clone_from(key);
                    return Some(Container::Compound(CompoundCloning::new(map)));
                }
            };
            self.out.push_unique(key.clone(), child);
        }
    }

    fn push(&mut self, child: Container<List, Compound>) {
        self.out
            .push_unique(std::mem::take(&mut self.key), child.into());
    }
}

enum ListCloning<'a> {
    Lists {
        source: slice::Iter<'a, List>,
        out: Vec<List>,
    },
    Compounds {
        source: slice::Iter<'a, Compound>,
        out: Vec<Compound>,
    },
}

impl<'a> ListCloning<'a> {
    fn new(items: Nested<'a>) -> Self {
        match items {
            Container::List(items) => ListCloning::Lists {
                source: items.iter(),
                out: Vec::with_capacity(items.len()),
            },
            Container::Compound(items) => ListCloning::Compounds {
                source: items.iter(),
                out: Vec::with_capacity(items.len()),
            },
        }
    }

    fn finish(self) -> List {
        match self {
            ListCloning::Lists { out, .. } => List::List(out),
            ListCloning::Compounds { out, .. } => List::Compound(out),
        }
    }
}

impl<'a> Parent<'a> for ListCloning<'a> {
    fn next_child(&mut self) -> Option<Cloning<'a>> {
        loop {
            match self {
                ListCloning::Lists { source, out } => match source.next()?.split() {
                    Split::Leaf(leaf) => out.push(leaf.to_list()),
                    Split::Container(items) => {
                        return Some(Container::List(ListCloning::new(items)));
                    }
                },
                ListCloning::Compounds { source, out } => {
                    let map = source.next()?;
                    if !map.values().all(is_leaf) {
                        return Some(Container::Compound(CompoundCloning::new(map)));
                    }
                    out.push(map.clone_leaves());
                }
            }
        }
    }

    fn push(&mut self, child: Container<List, Compound>) {
        match (self, child) {
            (ListCloning::Lists { out, .. }, Container::List(list)) => out.push(list),
            (ListCloning::Compounds { out, .. }, Container::Compound(map)) => out.push(map),
            _ => unreachable!("a list clones only children of its element tag"),
        }
    }
}

impl<'a> Parent<'a> for Cloning<'a> {
    fn next_child(&mut self) -> Option<Cloning<'a>> {
        match self {
            Container::List(list) => list.next_child(),
            Container::Compound(map) => map.next_child(),
        }
    }

    fn push(&mut self, child: Container<List, Compound>) {
        match self {
            Container::List(list) => list.push(child),
            Container::Compound(map) => map.push(child),
        }
    }
}

impl Cloning<'_> {
    fn finish(self) -> Container<List, Compound> {
        match self {
            Container::List(list) => Container::List(list.finish()),
            Container::Compound(map) => Container::Compound(map.out),
        }
    }
}

fn walk<'a>(root: &mut impl Parent<'a>) {
    let mut stack: Vec<Cloning<'a>> = Vec::new();
    loop {
        let child = match stack.last_mut() {
            Some(top) => top.next_child(),
            None => root.next_child(),
        };
        if let Some(child) = child {
            stack.push(child);
            continue;
        }
        let Some(done) = stack.pop() else {
            return;
        };
        let done = done.finish();
        match stack.last_mut() {
            Some(parent) => parent.push(done),
            None => root.push(done),
        }
    }
}
