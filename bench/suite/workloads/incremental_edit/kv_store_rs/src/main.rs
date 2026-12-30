//! Bounded 8-slot multi-tenant integer/metadata key-value store (idiomatic Rust).
//! Exact behavioral match to `examples/kv_store.sting`.

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Entry {
    pub owner: i32,
    pub key: i32,
    pub value: i32,
    pub meta: i32,
    pub version: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KvResult {
    pub status: i32,
    pub value: i32,
    pub meta: i32,
    pub version: i32,
}

impl KvResult {
    fn err(status: i32) -> Self {
        Self { status, value: 0, meta: 0, version: 0 }
    }
}

pub struct KvStore {
    slots: [Entry; 8],
    count: i32,
}

impl KvStore {
    pub fn new() -> Self {
        Self { slots: [Entry::default(); 8], count: 0 }
    }

    pub fn count(&self) -> i32 {
        self.count
    }

    pub fn owner_count(&self, owner: i32) -> i32 {
        if owner <= 0 {
            return -1;
        }
        self.slots.iter().filter(|e| e.owner == owner).count() as i32
    }

    pub fn put(&mut self, owner: i32, key: i32, value: i32, meta: i32) -> i32 {
        if owner <= 0 {
            return -1;
        }
        if let Some(slot) = self.slots.iter_mut().find(|e| e.owner != 0 && e.key == key) {
            if slot.owner != owner {
                return -4;
            }
            if slot.version == i32::MAX {
                return -5;
            }
            slot.value = value;
            slot.meta = meta;
            slot.version += 1;
            return 0;
        }
        let Some(free) = self.slots.iter_mut().find(|e| e.owner == 0) else {
            return -2;
        };
        *free = Entry { owner, key, value, meta, version: 1 };
        self.count += 1;
        0
    }

    pub fn get(&self, owner: i32, key: i32) -> KvResult {
        if owner <= 0 {
            return KvResult::err(-1);
        }
        match self.slots.iter().find(|e| e.owner == owner && e.key == key) {
            Some(e) => KvResult { status: 0, value: e.value, meta: e.meta, version: e.version },
            None => KvResult::err(-3),
        }
    }

    pub fn delete(&mut self, owner: i32, key: i32) -> i32 {
        if owner <= 0 {
            return -1;
        }
        let Some(slot) = self.slots.iter_mut().find(|e| e.owner != 0 && e.key == key) else {
            return -3;
        };
        if slot.owner != owner {
            return -3;
        }
        *slot = Entry::default();
        self.count -= 1;
        0
    }
}

fn main() {
    let mut st = KvStore::new();
    let (alice, bob) = (1, 2);

    assert_eq!(st.count(), 0);
    assert_eq!(st.get(alice, 10), KvResult::err(-3));
    assert_eq!(st.put(0, 10, 1, 0), -1);
    assert_eq!(st.put(-5, 10, 1, 0), -1);
    assert_eq!(st.get(0, 10).status, -1);
    assert_eq!(st.delete(-1, 10), -1);
    assert_eq!(st.owner_count(0), -1);

    assert_eq!(st.put(alice, 10, 100, 7), 0);
    assert_eq!(st.count(), 1);
    assert_eq!(st.get(alice, 10), KvResult { status: 0, value: 100, meta: 7, version: 1 });
    assert_eq!(st.put(alice, 10, 200, 9), 0);
    assert_eq!(st.count(), 1);
    assert_eq!(st.get(alice, 10), KvResult { status: 0, value: 200, meta: 9, version: 2 });

    assert_eq!(st.get(bob, 10), KvResult::err(-3));
    assert_eq!(st.get(bob, 10).status, st.get(bob, 999).status);
    assert_eq!(st.put(bob, 10, 999, 1), -4);
    assert_eq!(st.delete(bob, 10), -3);
    assert_eq!(st.get(alice, 10), KvResult { status: 0, value: 200, meta: 9, version: 2 });

    for (k, v) in [(11, 110), (12, 120), (13, 130)] {
        assert_eq!(st.put(alice, k, v, 1), 0);
    }
    for (k, v) in [(20, 200), (21, 210), (22, 220), (23, 230)] {
        assert_eq!(st.put(bob, k, v, 2), 0);
    }
    assert_eq!(st.count(), 8);
    assert_eq!(st.owner_count(alice), 4);
    assert_eq!(st.owner_count(bob), 4);
    assert_eq!(st.put(bob, 24, 240, 2), -2);

    assert_eq!(st.delete(alice, 11), 0);
    assert_eq!(st.delete(alice, 11), -3);
    assert_eq!(st.count(), 7);
    assert_eq!(st.put(bob, 24, 240, 2), 0);
    assert_eq!(st.count(), 8);
    assert_eq!(st.owner_count(alice), 3);
    assert_eq!(st.owner_count(bob), 5);
    assert_eq!(st.get(bob, 24), KvResult { status: 0, value: 240, meta: 2, version: 1 });
}
