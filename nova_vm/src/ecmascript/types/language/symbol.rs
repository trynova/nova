// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

mod data;

pub(crate) use data::*;

use crate::{
    ecmascript::{Agent, BUILTIN_STRING_MEMORY, Primitive, PropertyKey, String, Value},
    engine::{Bindable, HeapRootData, HeapRootRef, NoGcScope, Rootable, bindable_handle},
    heap::{
        ArenaAccess, BaseIndex, CompactionLists, CreateHeapData, Heap, HeapIndexHandle,
        HeapMarkAndSweep, HeapSweepWeakReference, WellKnownSymbols, WorkQueues, arena_vec_access,
    },
};

/// ### [6.1.5 The Symbol Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-symbol-type)
///
/// The Symbol type is the set of all non-String values that may be used as the
/// key of an Object property (6.1.7).
///
/// Each Symbol is unique and immutable.
///
/// Each Symbol has an immutable \[\[Description]] internal slot whose value is
/// either a String or undefined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Symbol<'a>(BaseIndex<'a, SymbolHeapData<'static>>);
bindable_handle!(Symbol);
arena_vec_access!(
    Symbol,
    'a,
    SymbolHeapData,
    symbols
);

/// Inner root repr type to hide WellKnownSymbolIndexes.
#[derive(Debug, Clone, Copy)]
enum SymbolRootReprInner {
    // Note: Handle a special case of avoiding rooting well-known symbols.
    WellKnown(WellKnownSymbols),
    HeapRef(HeapRootRef),
}

#[repr(transparent)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct SymbolRootRepr(SymbolRootReprInner);

impl<'a> Symbol<'a> {
    /// Returns the \[\[Description]] internal slot value of the Symbol.
    pub fn description(self, agent: &Agent) -> Option<String<'a>> {
        self.get(agent).description
    }

    /// Return the name for functions created using NamedEvaluation with a
    /// Symbol property key.
    ///
    /// ### [10.2.9 SetFunctionName ( F, name \[ , prefix \] )](https://tc39.es/ecma262/#sec-setfunctionname)
    /// ```text
    /// 2. If name is a Symbol, then
    /// a. Let description be name's [[Description]] value.
    /// c. Else, set name to the string-concatenation of "[", description, and
    ///    "]".
    /// b. If description is undefined, set name to the empty String.
    /// ```
    pub(crate) fn get_symbol_function_name(
        self,
        agent: &mut Agent,
        gc: NoGcScope<'a, '_>,
    ) -> String<'a> {
        // a. Let description be name's [[Description]] value.
        if let Some(description) = self.description(agent) {
            // c. Else, set name to the string-concatenation of
            //    "[", description, and "]".
            let description = description.to_string_lossy_(agent);
            String::from_string(agent, format!("[{description}]"), gc)
        } else {
            // b. If description is undefined, set name to the empty String.
            String::EMPTY_STRING.bind(gc)
        }
    }

    /// ### [20.4.3.3.1 SymbolDescriptiveString ( sym )](https://tc39.es/ecma262/#sec-symboldescriptivestring)
    pub(crate) fn descriptive_string(self, agent: &mut Agent, gc: NoGcScope<'a, '_>) -> String<'a> {
        // 1. Let desc be sym's [[Description]] value.
        if let Some(desc) = self.description(agent) {
            // 3. Assert: desc is a String.
            // 4. Return the string-concatenation of "Symbol(", desc, and ")".
            String::concat(
                agent,
                [
                    String::from_small_string("Symbol("),
                    desc,
                    String::from_small_string(")"),
                ],
                gc,
            )
        } else {
            // 2. If desc is undefined, set desc to the empty String.
            BUILTIN_STRING_MEMORY.Symbol__
        }
    }
}

impl From<WellKnownSymbols> for Symbol<'static> {
    fn from(value: WellKnownSymbols) -> Self {
        Symbol(BaseIndex::from_index_u32(value as u32))
    }
}

impl WellKnownSymbols {
    /// Convert this well-known symbol into a static PropertyKey.
    pub const fn to_property_key(self) -> PropertyKey<'static> {
        PropertyKey::Symbol(Symbol(BaseIndex::from_index_const(self as u32 as usize)))
    }
}

impl HeapMarkAndSweep for Symbol<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.symbols.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.symbols.shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for Symbol<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions.symbols.shift_weak_index(self.0).map(Self)
    }
}

impl<'a> CreateHeapData<SymbolHeapData<'a>, Symbol<'a>> for Heap {
    fn create(&mut self, data: SymbolHeapData<'a>) -> Symbol<'a> {
        self.symbols.push(data.unbind());
        self.alloc_counter += core::mem::size_of::<SymbolHeapData<'static>>();
        Symbol(BaseIndex::last(&self.symbols))
    }
}

// === OUTPUT OF primitive_handle! MACRO ADAPTED FOR Symbol ===
impl HeapIndexHandle for Symbol<'_> {
    const _DEF: Self = Self(BaseIndex::MAX);
    #[inline]
    fn from_index_u32(index: u32) -> Self {
        Self(BaseIndex::from_index_u32(index))
    }
    #[inline]
    fn get_index_u32(self) -> u32 {
        self.0.get_index_u32()
    }
}
impl Rootable for Symbol<'_> {
    type RootRepr = SymbolRootRepr;

    #[inline]
    fn to_root_repr(value: Self) -> Result<Self::RootRepr, HeapRootData> {
        WellKnownSymbols::try_from(value)
            .map(|s| SymbolRootRepr(SymbolRootReprInner::WellKnown(s)))
            .map_err(|_| HeapRootData::try_from(value).unwrap())
    }

    #[inline]
    fn from_root_repr(value: &Self::RootRepr) -> Result<Self, HeapRootRef> {
        match value.0 {
            SymbolRootReprInner::WellKnown(well_known) => Ok(Symbol::from(well_known)),
            SymbolRootReprInner::HeapRef(heap_root_ref) => Err(heap_root_ref),
        }
    }

    #[inline]
    fn from_heap_ref(heap_ref: HeapRootRef) -> Self::RootRepr {
        SymbolRootRepr(SymbolRootReprInner::HeapRef(heap_ref))
    }

    #[inline]
    fn from_heap_data(heap_data: HeapRootData) -> Option<Self> {
        match heap_data {
            HeapRootData::Symbol(s) => Some(s),
            _ => None,
        }
    }
}
impl TryFrom<HeapRootData> for Symbol<'_> {
    type Error = ();
    #[inline]
    fn try_from(value: HeapRootData) -> Result<Self, Self::Error> {
        match value {
            HeapRootData::Symbol(data) => Ok(data),
            _ => Err(()),
        }
    }
}
impl TryFrom<Symbol<'_>> for HeapRootData {
    type Error = ();
    #[inline]
    fn try_from(value: Symbol) -> Result<Self, ()> {
        if WellKnownSymbols::try_from(value).is_ok() {
            Err(())
        } else {
            Ok(Self::Symbol(value.unbind()))
        }
    }
}
impl<'a> From<Symbol<'a>> for Value<'a> {
    #[inline(always)]
    fn from(value: Symbol<'a>) -> Self {
        Self::Symbol(value)
    }
}
impl<'a> TryFrom<Value<'a>> for Symbol<'a> {
    type Error = ();
    #[inline]
    fn try_from(value: Value<'a>) -> Result<Self, Self::Error> {
        match value {
            Value::Symbol(data) => Ok(data),
            _ => Err(()),
        }
    }
}
impl<'a> From<Symbol<'a>> for Primitive<'a> {
    #[inline(always)]
    fn from(value: Symbol<'a>) -> Self {
        Self::Symbol(value)
    }
}
impl<'a> TryFrom<Primitive<'a>> for Symbol<'a> {
    type Error = ();
    #[inline]
    fn try_from(value: Primitive<'a>) -> Result<Self, Self::Error> {
        match value {
            Primitive::Symbol(data) => Ok(data),
            _ => Err(()),
        }
    }
}
// === END ===
