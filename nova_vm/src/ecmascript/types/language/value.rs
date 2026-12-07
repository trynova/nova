// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#[cfg(feature = "date")]
use crate::ecmascript::Date;
#[cfg(feature = "proposal-float16array")]
use crate::ecmascript::Float16Array;
#[cfg(all(feature = "proposal-float16array", feature = "shared-array-buffer"))]
use crate::ecmascript::SharedFloat16Array;
#[cfg(feature = "array-buffer")]
use crate::ecmascript::{
    ArrayBuffer, BigInt64Array, BigUint64Array, DataView, Float32Array, Float64Array, Int8Array,
    Int16Array, Int32Array, Uint8Array, Uint8ClampedArray, Uint16Array, Uint32Array,
};
#[cfg(feature = "regexp")]
use crate::ecmascript::{RegExp, RegExpStringIterator};
#[cfg(feature = "set")]
use crate::ecmascript::{Set, SetIterator};
#[cfg(feature = "shared-array-buffer")]
use crate::ecmascript::{
    SharedArrayBuffer, SharedBigInt64Array, SharedBigUint64Array, SharedDataView,
    SharedFloat32Array, SharedFloat64Array, SharedInt8Array, SharedInt16Array, SharedInt32Array,
    SharedUint8Array, SharedUint8ClampedArray, SharedUint16Array, SharedUint32Array,
};
#[cfg(feature = "temporal")]
use crate::ecmascript::{TemporalDuration, TemporalInstant, TemporalPlainTime};
#[cfg(feature = "weak-refs")]
use crate::ecmascript::{WeakMap, WeakRef, WeakSet};
use crate::{
    ecmascript::{
        Agent, Array, ArrayIterator, AsyncGenerator, BUILTIN_STRING_MEMORY, BigInt, BoundFunction,
        BuiltinConstructorFunction, BuiltinFunction, BuiltinPromiseFinallyFunction,
        BuiltinPromiseResolvingFunction, ECMAScriptFunction, EmbedderObject, Error,
        FinalizationRegistry, Function, Generator, HeapBigInt, HeapNumber, HeapString, JsResult,
        Map, MapIterator, Module, Number, Numeric, Object, OrdinaryObject, Primitive,
        PrimitiveObject, Promise, Proxy, SmallBigInt, SmallF64, SmallInteger, SmallString, String,
        StringIterator, Symbol, TryResult, UnmappedArguments, to_big_int, to_big_int64,
        to_big_uint64, to_int8, to_int16, to_int32, to_number, to_numeric, to_string, to_uint8,
        to_uint8_clamp, to_uint16, to_uint32, try_result_into_js, try_to_string,
    },
    engine::{
        Bindable, GcScope, HeapRootData, HeapRootRef, NoGcScope, Rootable, Scoped, bindable_handle,
    },
    heap::{
        ArenaAccess, CompactionLists, HeapIndexHandle, HeapMarkAndSweep, PrimitiveHeapAccess,
        WellKnownSymbols, WorkQueues,
    },
};

use core::{
    hash::{Hash, Hasher},
    mem::size_of,
};

/// ## [6.1 ECMAScript Language Types](https://tc39.es/ecma262/#sec-ecmascript-language-types)
///
/// The _Value_ is the main entry data type of the ECMAScript language. All data
/// within JavaScript code is expressed as Values, and they are separated into
/// two primary groups: primitives and objects. Primitives are `undefined`,
/// `null`, booleans, strings, numbers, bigints, and symbols. All other Values
/// are objects.
///
/// In Nova JavaScript engine, the Value is a normal Rust enum containing either
/// stack-allocated primitive data, or a [handle] referencing the heap-allocated
/// data of the Value. Objects are always heap-allocated, while primitives are
/// allocated on the stack when possible. A handle does not keep its
/// heap-allocated data from being garbage collected unless it has been
/// explicitly rooted into a [`Scoped`] or [`Global`].
///
/// ### Garbage collection and rooting
///
/// Garbage collection in Nova JavaScript engine can only happen by calling the
/// [`Agent::gc`] function, called also "a garbage collection safepoint", and
/// calling the function requires holding the [`GcScope`] marker type. This
/// marker is guaranteed to be unique from a usage stand point, meaning that
/// only one marker is active at any given time in the call graph, and therefore
/// a function can directly see if it contains safepoints by seeing if it holds
/// a [`GcScope`] and if it is passed to any other functions either by value or
/// by reborrowing using the [`GcScope::reborrow`] function.
///
/// When a safepoint exists in the function, all handles (Values and other
/// types, like Objects) invalidate at the safepoint. To detect this, handles
/// can be bound to the [`GcScope`] marker type by using the [`Bindable::bind`]
/// method which will make the handle automatically invalidate at safepoints. To
/// hold a handle past a safepoint, it is easiest to "root" it for the duration
/// of the current call stack using the [`Scopable::scope`] method.
///
/// [handle]: https://en.wikipedia.org/wiki/Handle_(computing)
/// [`Scoped`]: crate::engine::Scoped
/// [`Global`]: crate::engine::Global
/// [`GcScope`]: crate::engine::GcScope
/// [`GcScope::reborrow`]: crate::engine::GcScope::reborrow
/// [`Bindable::bind`]: crate::engine::Bindable::bind
/// [`Scopable::scope`]: crate::engine::Scopable::scope
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[repr(u8)]
pub enum Value<'a> {
    /// ### [6.1.1 The Undefined Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-undefined-type)
    #[default]
    Undefined = 1,

    /// ### [6.1.2 The Null Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-null-type)
    Null,

    /// ### [6.1.3 The Boolean Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-boolean-type)
    Boolean(bool),

    /// ### [6.1.4 The String Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-string-type)
    ///
    /// WTF-8 string on the heap. Accessing the data can only be done through
    /// the Agent. ECMAScript specification compliant WTF-16 indexing is
    /// implemented through an index mapping.
    String(HeapString<'a>),
    /// ### [6.1.4 The String Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-string-type)
    ///
    /// 7-byte WTF-8 string on the stack. End of the string is determined by the
    /// first 0xFF byte in the data. WTF-16 indexing is calculated on demand
    /// from the data.
    SmallString(SmallString),

    /// ### [6.1.5 The Symbol Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-symbol-type)
    Symbol(Symbol<'a>),

    /// ### [6.1.6.1 The Number Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-number-type)
    ///
    /// f64 on the heap. Accessing the data can only be done through the Agent.
    Number(HeapNumber<'a>),
    /// ### [6.1.6.1 The Number Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-number-type)
    ///
    /// 54-bit signed integer on the stack.
    Integer(SmallInteger),
    /// ### [6.1.6.1 The Number Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-number-type)
    ///
    /// f64 with 8 trailing zeroes on the stack that are cut off to produce a
    /// 56-bit value.
    SmallF64(SmallF64),

    /// ### [6.1.6.2 The BigInt Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-bigint-type)
    ///
    /// Unlimited size integer data on the heap. Accessing the data can only be
    /// done through the Agent.
    BigInt(HeapBigInt<'a>),
    /// ### [6.1.6.2 The BigInt Type](https://tc39.es/ecma262/#sec-ecmascript-language-types-bigint-type)
    ///
    /// 56-bit signed integer on the stack.
    SmallBigInt(SmallBigInt),

    /// ### [6.1.7 The Object Type](https://tc39.es/ecma262/#sec-object-type)
    Object(OrdinaryObject<'a>),

    // Functions
    /// ### [10.4.1 Bound Function Exotic Objects](https://tc39.es/ecma262/#sec-bound-function-exotic-objects)
    BoundFunction(BoundFunction<'a>),
    /// ## [10.3 Built-in Function Objects](https://tc39.es/ecma262/#sec-built-in-function-objects)
    BuiltinFunction(BuiltinFunction<'a>),
    /// ## [10.2 ECMAScript Function Objects](https://tc39.es/ecma262/#sec-ecmascript-function-objects)
    ECMAScriptFunction(ECMAScriptFunction<'a>),
    /// ### [4.4.36 built-in constructor](https://tc39.es/ecma262/#sec-built-in-constructor)
    ///
    /// A class built-in default constructor created in step 14 of
    /// ClassDefinitionEvaluation.
    BuiltinConstructorFunction(BuiltinConstructorFunction<'a>),
    /// Special built-in functions created to resolve or reject native [`Promise`]
    /// objects.
    ///
    /// [`Promise`]: crate::ecmascript::Promise
    BuiltinPromiseResolvingFunction(BuiltinPromiseResolvingFunction<'a>),
    /// Special functions created as part of `Promise.prototype.finally`.
    BuiltinPromiseFinallyFunction(BuiltinPromiseFinallyFunction<'a>),
    /// Placeholder.
    BuiltinProxyRevokerFunction,

    /// Primitive objects are special objects that hold a primitive value in their
    /// internal data.
    PrimitiveObject(PrimitiveObject<'a>),

    // Well-known object types
    // Roughly corresponding to 6.1.7.4 Well-Known Intrinsic Objects
    // https://tc39.es/ecma262/#sec-well-known-intrinsic-objects
    // and 18 ECMAScript Standard Built-in Objects
    // https://tc39.es/ecma262/#sec-ecmascript-standard-built-in-objects
    /// ### [10.4.4 Arguments Exotic Objects](https://tc39.es/ecma262/#sec-arguments-exotic-objects)
    ///
    /// An unmapped arguments object is an ordinary object with an additional
    /// internal slot \[\[ParameterMap]] whose value is always **undefined**.
    Arguments(UnmappedArguments<'a>),
    // TODO: MappedArguments(MappedArgumentsObject),
    /// ### [10.4.2 Array Exotic Objects](https://tc39.es/ecma262/#sec-array-exotic-objects)
    Array(Array<'a>),
    #[cfg(feature = "date")]
    /// ## [21.4 Date Objects](https://tc39.es/ecma262/#sec-date-objects)
    Date(Date<'a>),
    #[cfg(feature = "temporal")]
    /// # [8 Temporal.Instant Objects](https://tc39.es/proposal-temporal/#sec-temporal-instant-objects)
    Instant(TemporalInstant<'a>),
    #[cfg(feature = "temporal")]
    /// # [7 Temporal.Duration Objects](https://tc39.es/proposal-temporal/#sec-temporal-duration-objects)
    Duration(TemporalDuration<'a>),
    #[cfg(feature = "temporal")]
    /// # [4 Temporal.PlainTime Objects](https://tc39.es/proposal-temporal/#sec-temporal-plaintime-objects)
    PlainTime(TemporalPlainTime<'a>),
    /// ## [20.5 Error Objects](https://tc39.es/ecma262/#sec-error-objects)
    Error(Error<'a>),
    /// ## [26.2 FinalizationRegistry Objects](https://tc39.es/ecma262/#sec-finalization-registry-objects)
    FinalizationRegistry(FinalizationRegistry<'a>),
    /// ## [24.1 Map Objects](https://tc39.es/ecma262/#sec-map-objects)
    Map(Map<'a>),
    /// ## [27.2 Promise Objects](https://tc39.es/ecma262/#sec-promise-objects)
    Promise(Promise<'a>),
    /// ## [28.2 Proxy Objects](https://tc39.es/ecma262/#sec-proxy-objects)
    Proxy(Proxy<'a>),
    #[cfg(feature = "regexp")]
    /// ## [22.2 RegExp (Regular Expression) Objects](https://tc39.es/ecma262/#sec-regexp-regular-expression-objects)
    RegExp(RegExp<'a>),
    #[cfg(feature = "set")]
    /// ## [24.2 Set Objects](https://tc39.es/ecma262/#sec-set-objects)
    Set(Set<'a>),
    #[cfg(feature = "weak-refs")]
    /// ## [24.3 WeakMap Objects](https://tc39.es/ecma262/#sec-weakmap-objects)
    WeakMap(WeakMap<'a>),
    #[cfg(feature = "weak-refs")]
    /// ## [26.1 WeakRef Objects](https://tc39.es/ecma262/#sec-weak-ref-objects)
    WeakRef(WeakRef<'a>),
    #[cfg(feature = "weak-refs")]
    /// ## [24.4 WeakSet Objects](https://tc39.es/ecma262/#sec-weakset-objects)
    WeakSet(WeakSet<'a>),

    /// ## [25.1 ArrayBuffer Objects](https://tc39.es/ecma262/#sec-arraybuffer-objects)
    #[cfg(feature = "array-buffer")]
    ArrayBuffer(ArrayBuffer<'a>),
    /// ## [25.2 SharedArrayBuffer Objects](https://tc39.es/ecma262/#sec-sharedarraybuffer-objects)
    #[cfg(feature = "shared-array-buffer")]
    SharedArrayBuffer(SharedArrayBuffer<'a>),
    /// ## [25.3 DataView Objects](https://tc39.es/ecma262/#sec-dataview-objects)
    #[cfg(feature = "array-buffer")]
    DataView(DataView<'a>),
    /// ## [25.3 DataView Objects](https://tc39.es/ecma262/#sec-dataview-objects)
    ///
    /// A variant of DataView Objects viewing a SharedArrayBuffer.
    #[cfg(feature = "shared-array-buffer")]
    SharedDataView(SharedDataView<'a>),
    // ### [23.2 TypedArray Objects](https://tc39.es/ecma262/#sec-typedarray-objects)
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.17 Int8Array ( . . . )](https://tc39.es/ecma262/#sec-int8array)
    ///
    /// An `i8` view into an ArrayBuffer.
    Int8Array(Int8Array<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.35 Uint8Array ( . . . )](https://tc39.es/ecma262/#sec-uint8array)
    ///
    /// A `u8` view into an ArrayBuffer.
    Uint8Array(Uint8Array<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.36 Uint8ClampedArray ( . . . )](https://tc39.es/ecma262/#sec-uint8clampedarray)
    ///
    /// A `u8` view into an ArrayBuffer with clamping behaviour on assignment.
    Uint8ClampedArray(Uint8ClampedArray<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.18 Int16Array ( . . . )](https://tc39.es/ecma262/#sec-int16array)
    ///
    /// An `i16` view into an ArrayBuffer.
    Int16Array(Int16Array<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.37 Uint16Array ( . . . )](https://tc39.es/ecma262/#sec-uint16array)
    ///
    /// A `u16` view into an ArrayBuffer.
    Uint16Array(Uint16Array<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.19 Int32Array ( . . . )](https://tc39.es/ecma262/#sec-int32array)
    ///
    /// An `i32` view into an ArrayBuffer.
    Int32Array(Int32Array<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.38 Uint32Array ( . . . )](https://tc39.es/ecma262/#sec-uint32array)
    ///
    /// A `u32` view into an ArrayBuffer.
    Uint32Array(Uint32Array<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.5 BigInt64Array ( . . . )](https://tc39.es/ecma262/#sec-constructor-properties-of-the-global-object-bigint64array)
    ///
    /// An `i64` view into an ArrayBuffer.
    BigInt64Array(BigInt64Array<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.6 BigUint64Array ( . . . )](https://tc39.es/ecma262/#sec-constructor-properties-of-the-global-object-biguint64array)
    ///
    /// A `u64` view into an ArrayBuffer.
    BigUint64Array(BigUint64Array<'a>),
    #[cfg(feature = "proposal-float16array")]
    /// ### [19.3.13 Float16Array ( . . . )](https://tc39.es/ecma262/#sec-float16array)
    ///
    /// An `f16` view into an ArrayBuffer.
    Float16Array(Float16Array<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.13 Float32Array ( . . . )](https://tc39.es/ecma262/#sec-float32array)
    ///
    /// An `f32` view into an ArrayBuffer.
    Float32Array(Float32Array<'a>),
    #[cfg(feature = "array-buffer")]
    /// ### [19.3.13 Float64Array ( . . . )](https://tc39.es/ecma262/#sec-float64array)
    ///
    /// An `f64` view into an ArrayBuffer.
    Float64Array(Float64Array<'a>),

    // ### [23.2 TypedArray Objects](https://tc39.es/ecma262/#sec-typedarray-objects)
    //
    // Variants of TypedArray Objects viewing a SharedArrayBuffer.
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.17 Int8Array ( . . . )](https://tc39.es/ecma262/#sec-int8array)
    ///
    /// An `i8` view into a SharedArrayBuffer.
    SharedInt8Array(SharedInt8Array<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.35 Uint8Array ( . . . )](https://tc39.es/ecma262/#sec-uint8array)
    ///
    /// A `u8` view into a SharedArrayBuffer.
    SharedUint8Array(SharedUint8Array<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.36 Uint8ClampedArray ( . . . )](https://tc39.es/ecma262/#sec-uint8clampedarray)
    ///
    /// A `u8` view into an ArrayBuffer with clamping behaviour o Sharedassignment.
    SharedUint8ClampedArray(SharedUint8ClampedArray<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.18 Int16Array ( . . . )](https://tc39.es/ecma262/#sec-int16array)
    ///
    /// An `i16` view into a SharedArrayBuffer.
    SharedInt16Array(SharedInt16Array<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.37 Uint16Array ( . . . )](https://tc39.es/ecma262/#sec-uint16array)
    ///
    /// A `u16` view into a SharedArrayBuffer.
    SharedUint16Array(SharedUint16Array<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.19 Int32Array ( . . . )](https://tc39.es/ecma262/#sec-int32array)
    ///
    /// An `i32` view into a SharedArrayBuffer.
    SharedInt32Array(SharedInt32Array<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.38 Uint32Array ( . . . )](https://tc39.es/ecma262/#sec-uint32array)
    ///
    /// A `u32` view into a SharedArrayBuffer.
    SharedUint32Array(SharedUint32Array<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.5 BigInt64Array ( . . . )](https://tc39.es/ecma262/#sec-constructor-properties-of-the-global-object-bigint64array)
    ///
    /// An `i64` view into a SharedArrayBuffer.
    SharedBigInt64Array(SharedBigInt64Array<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.6 BigUint64Array ( . . . )](https://tc39.es/ecma262/#sec-constructor-properties-of-the-global-object-biguint64array)
    ///
    /// A `u64` view into a SharedArrayBuffer.
    SharedBigUint64Array(SharedBigUint64Array<'a>),
    #[cfg(all(feature = "proposal-float16array", feature = "shared-array-buffer"))]
    /// ### [19.3.13 Float16Array ( . . . )](https://tc39.es/ecma262/#sec-float16array)
    ///
    /// An `f16` view into a SharedArrayBuffer.
    SharedFloat16Array(SharedFloat16Array<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.13 Float32Array ( . . . )](https://tc39.es/ecma262/#sec-float32array)
    ///
    /// An `f32` view into a SharedArrayBuffer.
    SharedFloat32Array(SharedFloat32Array<'a>),
    #[cfg(feature = "shared-array-buffer")]
    /// ### [19.3.13 Float64Array ( . . . )](https://tc39.es/ecma262/#sec-float64array)
    ///
    /// An `f64` view into a SharedArrayBuffer.
    SharedFloat64Array(SharedFloat64Array<'a>),

    // Iterator objects
    /// ## [27.6 AsyncGenerator Objects](https://tc39.es/ecma262/#sec-asyncgenerator-objects)
    AsyncGenerator(AsyncGenerator<'a>),
    /// ### [23.1.5 Array Iterator Objects](https://tc39.es/ecma262/#sec-array-iterator-objects)
    ArrayIterator(ArrayIterator<'a>),
    #[cfg(feature = "set")]
    /// ### [24.2.6 Set Iterator Objects](https://tc39.es/ecma262/#sec-set-iterator-objects)
    SetIterator(SetIterator<'a>),
    #[cfg(feature = "set")]
    /// ### [24.1.5 Map Iterator Objects](https://tc39.es/ecma262/#sec-map-iterator-objects)
    MapIterator(MapIterator<'a>),
    /// ### [22.1.5 String Iterator Objects](https://tc39.es/ecma262/#sec-string-iterator-objects)
    StringIterator(StringIterator<'a>),
    #[cfg(feature = "regexp")]
    /// ### [22.2.9 RegExp String Iterator Objects](https://tc39.es/ecma262/#sec-regexp-string-iterator-objects)
    RegExpStringIterator(RegExpStringIterator<'a>),
    /// ## [27.5 Generator Objects](https://tc39.es/ecma262/#sec-generator-objects)
    Generator(Generator<'a>),

    /// ### [10.4.6 Module Namespace Exotic Objects](https://tc39.es/ecma262/#sec-module-namespace-exotic-objects)
    Module(Module<'a>),

    /// Embedder objects are intended for embedders to create objects with
    /// native data embedded into them.
    EmbedderObject(EmbedderObject<'a>) = 0x7f,
}

/// We want to guarantee that all handles to JS values are register sized. This
/// assert must never be removed or broken.
const _VALUE_SIZE_IS_WORD: () = assert!(size_of::<Value>() == size_of::<usize>());
/// We may also want to keep Option<Value> register sized so that eg. holes in
/// arrays do not start requiring extra bookkeeping.
const _OPTIONAL_VALUE_SIZE_IS_WORD: () = assert!(size_of::<Option<Value>>() == size_of::<usize>());

const fn value_discriminant(value: Value) -> u8 {
    // SAFETY: Because `Self` is marked `repr(u8)`, its layout is a `repr(C)` `union`
    // between `repr(C)` structs, each of which has the `u8` discriminant as its first
    // field, so we can read the discriminant without offsetting the pointer.
    unsafe { *(&value as *const Value).cast::<u8>() }
}

pub(crate) const UNDEFINED_DISCRIMINANT: u8 = value_discriminant(Value::Undefined);
pub(crate) const NULL_DISCRIMINANT: u8 = value_discriminant(Value::Null);
pub(crate) const BOOLEAN_DISCRIMINANT: u8 = value_discriminant(Value::Boolean(true));
pub(crate) const STRING_DISCRIMINANT: u8 = value_discriminant(Value::String(HeapString::_DEF));
pub(crate) const SMALL_STRING_DISCRIMINANT: u8 =
    value_discriminant(Value::SmallString(SmallString::EMPTY));
pub(crate) const SYMBOL_DISCRIMINANT: u8 = value_discriminant(Value::Symbol(Symbol::_DEF));
pub(crate) const NUMBER_DISCRIMINANT: u8 = value_discriminant(Value::Number(HeapNumber::_DEF));
pub(crate) const INTEGER_DISCRIMINANT: u8 =
    value_discriminant(Value::Integer(SmallInteger::zero()));
pub(crate) const FLOAT_DISCRIMINANT: u8 = value_discriminant(Value::SmallF64(SmallF64::_DEF));
pub(crate) const BIGINT_DISCRIMINANT: u8 = value_discriminant(Value::BigInt(HeapBigInt::_DEF));
pub(crate) const SMALL_BIGINT_DISCRIMINANT: u8 =
    value_discriminant(Value::SmallBigInt(SmallBigInt::zero()));
pub(crate) const OBJECT_DISCRIMINANT: u8 = value_discriminant(Value::Object(OrdinaryObject::_DEF));
pub(crate) const ARRAY_DISCRIMINANT: u8 = value_discriminant(Value::Array(Array::_DEF));
#[cfg(feature = "date")]
pub(crate) const DATE_DISCRIMINANT: u8 = value_discriminant(Value::Date(Date::_DEF));
#[cfg(feature = "temporal")]
pub(crate) const INSTANT_DISCRIMINANT: u8 =
    value_discriminant(Value::Instant(TemporalInstant::_DEF));
#[cfg(feature = "temporal")]
pub(crate) const DURATION_DISCRIMINANT: u8 =
    value_discriminant(Value::Duration(TemporalDuration::_DEF));
#[cfg(feature = "temporal")]
pub(crate) const PLAIN_TIME_DISCRIMINANT: u8 =
    value_discriminant(Value::PlainTime(TemporalPlainTime::_DEF));
pub(crate) const ERROR_DISCRIMINANT: u8 = value_discriminant(Value::Error(Error::_DEF));
pub(crate) const BUILTIN_FUNCTION_DISCRIMINANT: u8 =
    value_discriminant(Value::BuiltinFunction(BuiltinFunction::_DEF));
pub(crate) const ECMASCRIPT_FUNCTION_DISCRIMINANT: u8 =
    value_discriminant(Value::ECMAScriptFunction(ECMAScriptFunction::_DEF));
pub(crate) const BOUND_FUNCTION_DISCRIMINANT: u8 =
    value_discriminant(Value::BoundFunction(BoundFunction::_DEF));
#[cfg(feature = "regexp")]
pub(crate) const REGEXP_DISCRIMINANT: u8 = value_discriminant(Value::RegExp(RegExp::_DEF));

pub(crate) const BUILTIN_CONSTRUCTOR_FUNCTION_DISCRIMINANT: u8 = value_discriminant(
    Value::BuiltinConstructorFunction(BuiltinConstructorFunction::_DEF),
);
pub(crate) const BUILTIN_PROMISE_RESOLVING_FUNCTION_DISCRIMINANT: u8 = value_discriminant(
    Value::BuiltinPromiseResolvingFunction(BuiltinPromiseResolvingFunction::_DEF),
);
pub(crate) const BUILTIN_PROMISE_FINALLY_FUNCTION_DISCRIMINANT: u8 = value_discriminant(
    Value::BuiltinPromiseFinallyFunction(BuiltinPromiseFinallyFunction::_DEF),
);
pub(crate) const BUILTIN_PROXY_REVOKER_FUNCTION: u8 =
    value_discriminant(Value::BuiltinProxyRevokerFunction);
pub(crate) const PRIMITIVE_OBJECT_DISCRIMINANT: u8 =
    value_discriminant(Value::PrimitiveObject(PrimitiveObject::_DEF));
pub(crate) const ARGUMENTS_DISCRIMINANT: u8 =
    value_discriminant(Value::Arguments(UnmappedArguments::_DEF));
pub(crate) const FINALIZATION_REGISTRY_DISCRIMINANT: u8 =
    value_discriminant(Value::FinalizationRegistry(FinalizationRegistry::_DEF));
pub(crate) const MAP_DISCRIMINANT: u8 = value_discriminant(Value::Map(Map::_DEF));
pub(crate) const PROMISE_DISCRIMINANT: u8 = value_discriminant(Value::Promise(Promise::_DEF));
pub(crate) const PROXY_DISCRIMINANT: u8 = value_discriminant(Value::Proxy(Proxy::_DEF));
#[cfg(feature = "set")]
pub(crate) const SET_DISCRIMINANT: u8 = value_discriminant(Value::Set(Set::_DEF));
#[cfg(feature = "weak-refs")]
pub(crate) const WEAK_MAP_DISCRIMINANT: u8 = value_discriminant(Value::WeakMap(WeakMap::_DEF));
#[cfg(feature = "weak-refs")]
pub(crate) const WEAK_REF_DISCRIMINANT: u8 = value_discriminant(Value::WeakRef(WeakRef::_DEF));
#[cfg(feature = "weak-refs")]
pub(crate) const WEAK_SET_DISCRIMINANT: u8 = value_discriminant(Value::WeakSet(WeakSet::_DEF));

#[cfg(feature = "array-buffer")]
pub(crate) const ARRAY_BUFFER_DISCRIMINANT: u8 =
    value_discriminant(Value::ArrayBuffer(ArrayBuffer::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const DATA_VIEW_DISCRIMINANT: u8 = value_discriminant(Value::DataView(DataView::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const INT_8_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Int8Array(Int8Array::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const UINT_8_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Uint8Array(Uint8Array::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const UINT_8_CLAMPED_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Uint8ClampedArray(Uint8ClampedArray::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const INT_16_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Int16Array(Int16Array::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const UINT_16_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Uint16Array(Uint16Array::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const INT_32_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Int32Array(Int32Array::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const UINT_32_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Uint32Array(Uint32Array::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const BIGINT_64_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::BigInt64Array(BigInt64Array::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const BIGUINT_64_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::BigUint64Array(BigUint64Array::_DEF));
#[cfg(feature = "proposal-float16array")]
pub(crate) const FLOAT_16_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Float16Array(Float16Array::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const FLOAT_32_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Float32Array(Float32Array::_DEF));
#[cfg(feature = "array-buffer")]
pub(crate) const FLOAT_64_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::Float64Array(Float64Array::_DEF));

#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_ARRAY_BUFFER_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedArrayBuffer(SharedArrayBuffer::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_DATA_VIEW_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedDataView(SharedDataView::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_INT_8_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedInt8Array(SharedInt8Array::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_UINT_8_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedUint8Array(SharedUint8Array::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_UINT_8_CLAMPED_ARRAY_DISCRIMINANT: u8 = value_discriminant(
    Value::SharedUint8ClampedArray(SharedUint8ClampedArray::_DEF),
);
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_INT_16_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedInt16Array(SharedInt16Array::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_UINT_16_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedUint16Array(SharedUint16Array::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_INT_32_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedInt32Array(SharedInt32Array::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_UINT_32_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedUint32Array(SharedUint32Array::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_BIGINT_64_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedBigInt64Array(SharedBigInt64Array::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_BIGUINT_64_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedBigUint64Array(SharedBigUint64Array::_DEF));
#[cfg(all(feature = "proposal-float16array", feature = "shared-array-buffer"))]
pub(crate) const SHARED_FLOAT_16_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedFloat16Array(SharedFloat16Array::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_FLOAT_32_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedFloat32Array(SharedFloat32Array::_DEF));
#[cfg(feature = "shared-array-buffer")]
pub(crate) const SHARED_FLOAT_64_ARRAY_DISCRIMINANT: u8 =
    value_discriminant(Value::SharedFloat64Array(SharedFloat64Array::_DEF));

pub(crate) const ASYNC_GENERATOR_DISCRIMINANT: u8 =
    value_discriminant(Value::AsyncGenerator(AsyncGenerator::_DEF));
pub(crate) const ARRAY_ITERATOR_DISCRIMINANT: u8 =
    value_discriminant(Value::ArrayIterator(ArrayIterator::_DEF));
#[cfg(feature = "set")]
pub(crate) const SET_ITERATOR_DISCRIMINANT: u8 =
    value_discriminant(Value::SetIterator(SetIterator::_DEF));
#[cfg(feature = "set")]
pub(crate) const MAP_ITERATOR_DISCRIMINANT: u8 =
    value_discriminant(Value::MapIterator(MapIterator::_DEF));
pub(crate) const STRING_ITERATOR_DISCRIMINANT: u8 =
    value_discriminant(Value::StringIterator(StringIterator::_DEF));
#[cfg(feature = "regexp")]
pub(crate) const REGEXP_STRING_ITERATOR_DISCRIMINANT: u8 =
    value_discriminant(Value::RegExpStringIterator(RegExpStringIterator::_DEF));
pub(crate) const GENERATOR_DISCRIMINANT: u8 = value_discriminant(Value::Generator(Generator::_DEF));
pub(crate) const MODULE_DISCRIMINANT: u8 = value_discriminant(Value::Module(Module::_DEF));
pub(crate) const EMBEDDER_OBJECT_DISCRIMINANT: u8 =
    value_discriminant(Value::EmbedderObject(EmbedderObject::_DEF));

impl<'a> Value<'a> {
    /// Scope a stack-only Value. Stack-only Values are primitives that do not
    /// need to store any data on the heap, hence scoping them is effectively a
    /// no-op. These Values are also not concerned with the garbage collector.
    ///
    /// ## Panics
    ///
    /// If the Value is not stack-only, this method will panic.
    pub const fn scope_static<'scope>(
        self,
        _gc: NoGcScope<'_, 'scope>,
    ) -> Scoped<'scope, Value<'static>> {
        let key_root_repr = match self {
            Value::Undefined => ValueRootRepr::Undefined,
            Value::Null => ValueRootRepr::Null,
            Value::Boolean(bool) => ValueRootRepr::Boolean(bool),
            Value::SmallString(small_string) => ValueRootRepr::SmallString(small_string),
            Value::Integer(small_integer) => ValueRootRepr::Integer(small_integer),
            Value::SmallF64(small_string) => ValueRootRepr::SmallF64(small_string),
            Value::SmallBigInt(small_string) => ValueRootRepr::SmallBigInt(small_string),
            _ => panic!("Value required rooting"),
        };
        Scoped::from_root_repr(key_root_repr)
    }

    /// Create a [Value] from a UTF-8 string slice.
    ///
    /// This copies the string data.
    pub fn from_str(agent: &mut Agent, str: &str, gc: NoGcScope<'a, '_>) -> Value<'a> {
        String::from_str(agent, str, gc).into()
    }

    /// Create a [Value] from an owned Rust [`String`].
    ///
    /// This does not copy the string data.
    ///
    /// [`String`]: std::string::String
    pub fn from_string(
        agent: &mut Agent,
        string: std::string::String,
        gc: NoGcScope<'a, '_>,
    ) -> Value<'a> {
        String::from_string(agent, string, gc).into()
    }

    /// Create a [Value] from a statically allocated UTF-8 string slice.
    ///
    /// This does not copy the string data.
    pub fn from_static_str(
        agent: &mut Agent,
        str: &'static str,
        gc: NoGcScope<'a, '_>,
    ) -> Value<'a> {
        String::from_static_str(agent, str, gc).into()
    }

    /// Create a [Value] from an f64.
    pub fn from_f64(agent: &mut Agent, value: f64, gc: NoGcScope<'a, '_>) -> Value<'a> {
        Number::from_f64(agent, value, gc).into()
    }

    /// Create a [Value] from an i64.
    pub fn from_i64(agent: &mut Agent, value: i64, gc: NoGcScope<'a, '_>) -> Value<'a> {
        Number::from_i64(agent, value, gc).into()
    }

    /// Get the canonical `NaN` value.
    pub fn nan() -> Self {
        Number::nan().into()
    }

    /// Get the `+Infinity` value.
    pub fn pos_inf() -> Self {
        Number::pos_inf().into()
    }

    /// Get the `-Infinity` value.
    pub fn neg_inf() -> Self {
        Number::neg_inf().into()
    }

    /// Get the `+0` value.
    pub fn pos_zero() -> Self {
        Number::pos_zero().into()
    }

    /// Get the `-0` value.
    pub fn neg_zero() -> Self {
        Number::neg_zero().into()
    }

    /// Returns `true` if this is the JavaScript boolean value `true`.
    pub fn is_true(self) -> bool {
        matches!(self, Value::Boolean(true))
    }

    /// Returns `true` if this is the JavaScript boolean value `false`.
    pub fn is_false(self) -> bool {
        matches!(self, Value::Boolean(false))
    }

    /// Returns `true` if this is a JavaScript object.
    pub fn is_object(self) -> bool {
        super::Object::try_from(self).is_ok()
    }

    /// Returns `true` if this is a JavaScript function.
    pub fn is_function(self) -> bool {
        Function::try_from(self).is_ok()
    }

    /// Returns `true` if this is a primitive value.
    pub fn is_primitive(self) -> bool {
        Primitive::try_from(self).is_ok()
    }

    /// Returns `true` if this is a String.
    pub fn is_string(self) -> bool {
        matches!(self, Value::String(_) | Value::SmallString(_))
    }

    /// Returns `true` if this is a boolean.
    pub fn is_boolean(self) -> bool {
        matches!(self, Value::Boolean(_))
    }

    /// Returns `true` if this is `null`.
    pub fn is_null(self) -> bool {
        matches!(self, Value::Null)
    }

    /// Returns `true` if this is `undefined`.
    pub fn is_undefined(self) -> bool {
        matches!(self, Value::Undefined)
    }

    /// Returns `true` if this is `+0`.
    pub fn is_pos_zero(self, agent: &Agent) -> bool {
        Number::try_from(self).is_ok_and(|n| n.is_pos_zero_(agent))
            || BigInt::try_from(self).is_ok_and(|n| n.is_zero(agent))
    }

    /// Returns `true` if this is `-0`.
    pub fn is_neg_zero(self, agent: &Agent) -> bool {
        Number::try_from(self).is_ok_and(|n| n.is_neg_zero_(agent))
    }

    /// Returns `true` if this is `+Infinity`.
    pub fn is_pos_infinity(self, agent: &Agent) -> bool {
        Number::try_from(self)
            .map(|n| n.is_pos_infinity_(agent))
            .unwrap_or(false)
    }

    /// Returns `true` if this is `-Infinity`.
    pub fn is_neg_infinity(self, agent: &Agent) -> bool {
        Number::try_from(self)
            .map(|n| n.is_neg_infinity_(agent))
            .unwrap_or(false)
    }

    /// Returns `true` if this is `NaN`.
    pub fn is_nan(self, agent: &Agent) -> bool {
        Number::try_from(self)
            .map(|n| n.is_nan_(agent))
            .unwrap_or(false)
    }

    /// Returns `true` if this is a BigInt.
    pub fn is_bigint(self) -> bool {
        matches!(self, Value::BigInt(_) | Value::SmallBigInt(_))
    }

    /// Returns `true` if this is a Symbol.
    pub fn is_symbol(self) -> bool {
        matches!(self, Value::Symbol(_))
    }

    /// Returns `true` if this is a numeric Value.
    pub fn is_numeric(self) -> bool {
        matches!(
            self,
            Value::Number(_)
                | Value::SmallF64(_)
                | Value::Integer(_)
                | Value::BigInt(_)
                | Value::SmallBigInt(_)
        )
    }

    /// Returns `true` if this is a Number.
    pub fn is_number(self) -> bool {
        matches!(
            self,
            Value::Number(_) | Value::SmallF64(_) | Value::Integer(_)
        )
    }

    /// Returns `true` if this is a safe integer.
    pub fn is_integer(self) -> bool {
        matches!(self, Value::Integer(_))
    }

    /// Returns `true` if this is the empty string (`""`).
    pub fn is_empty_string(self) -> bool {
        if let Value::SmallString(s) = self {
            s.is_empty()
        } else {
            false
        }
    }

    /// ### [7.1.4 ToNumber ( argument )](https://tc39.es/ecma262/#sec-tonumber)
    pub fn to_number<'gc>(
        self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Number<'gc>> {
        to_number(agent, self, gc)
    }

    /// ### [7.1.13 ToBigInt ( argument )](https://tc39.es/ecma262/#sec-tobigint)
    pub fn to_bigint<'gc>(
        self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, BigInt<'gc>> {
        to_big_int(agent, self, gc)
    }

    /// ### [7.1.3 ToNumeric ( value )](https://tc39.es/ecma262/#sec-tonumeric)
    pub fn to_numeric<'gc>(
        self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Numeric<'gc>> {
        to_numeric(agent, self, gc)
    }

    #[inline]
    /// ### [7.1.6 ToInt32 ( argument )](https://tc39.es/ecma262/#sec-toint32)
    pub fn to_int32<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, i32> {
        to_int32(agent, self, gc)
    }

    #[inline]
    /// ### [7.1.7 ToUint32 ( argument )](https://tc39.es/ecma262/#sec-touint32)
    pub fn to_uint32<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, u32> {
        to_uint32(agent, self, gc)
    }

    #[inline]
    /// ### [7.1.8 ToInt16 ( argument )](https://tc39.es/ecma262/#sec-toint16)
    pub fn to_int16<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, i16> {
        to_int16(agent, self, gc)
    }

    #[inline]
    /// ### [7.1.9 ToUint16 ( argument )](https://tc39.es/ecma262/#sec-touint16)
    pub fn to_uint16<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, u16> {
        to_uint16(agent, self, gc)
    }

    #[inline]
    /// ### [7.1.10 ToInt8 ( argument )](https://tc39.es/ecma262/#sec-toint8)
    pub fn to_int8<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, i8> {
        to_int8(agent, self, gc)
    }

    #[inline]
    /// ### [7.1.11 ToUint8 ( argument )](https://tc39.es/ecma262/#sec-touint8)
    pub fn to_uint8<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, u8> {
        to_uint8(agent, self, gc)
    }

    #[inline]
    /// ### [7.1.12 ToUint8Clamp ( argument )](https://tc39.es/ecma262/#sec-touint8clamp)
    pub fn to_uint8_clamp<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, u8> {
        to_uint8_clamp(agent, self, gc)
    }

    #[inline]
    /// ### [7.1.15 ToBigInt64 ( argument )](https://tc39.es/ecma262/#sec-tobigint64)
    pub fn to_big_int64<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, i64> {
        to_big_int64(agent, self, gc)
    }

    #[inline]
    /// ### [7.1.16 ToBigUint64 ( argument )](https://tc39.es/ecma262/#sec-tobiguint64)
    pub fn to_big_uint64<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, u64> {
        to_big_uint64(agent, self, gc)
    }

    /// ### [7.1.17 ToString ( argument )](https://tc39.es/ecma262/#sec-tostring)
    pub fn to_string<'gc>(
        self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, String<'gc>> {
        to_string(agent, self, gc)
    }

    /// ### [7.1.17 ToString ( argument )](https://tc39.es/ecma262/#sec-tostring)
    ///
    /// Variant of the `ToString` abstract operation that will never call into
    /// JavaScript and therefore can never trigger garbage collection.
    pub fn try_to_string<'gc>(
        self,
        agent: &mut Agent,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, String<'gc>> {
        try_to_string(agent, self, gc)
    }

    /// A string conversion that will never throw, meant for things like
    /// displaying exceptions.
    pub fn string_repr<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> String<'gc> {
        if let Value::Symbol(symbol_idx) = self {
            // ToString of a symbol always throws. We use the descriptive
            // string instead (the result of `String(symbol)`).
            let gc = gc.into_nogc();
            return symbol_idx.unbind().descriptive_string(agent, gc);
        };
        match self.to_string(agent, gc) {
            Ok(result) => result,
            _ => map_object_to_static_string_repr(self),
        }
    }

    /// A string conversion that will never throw, meant for things like
    /// displaying exceptions.
    pub fn try_string_repr<'gc>(self, agent: &mut Agent, gc: NoGcScope<'gc, '_>) -> String<'gc> {
        if let Value::Symbol(symbol_idx) = self {
            // ToString of a symbol always throws. We use the descriptive
            // string instead (the result of `String(symbol)`).
            return symbol_idx.unbind().descriptive_string(agent, gc);
        };
        match try_result_into_js(self.try_to_string(agent, gc)).unwrap() {
            Some(result) => result,
            None => map_object_to_static_string_repr(self),
        }
    }

    /// # [ℝ](https://tc39.es/ecma262/#%E2%84%9D)
    pub fn to_real<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> JsResult<'gc, f64> {
        Ok(match self {
            Value::Number(n) => *n.get(agent),
            Value::Integer(i) => i.into_i64() as f64,
            Value::SmallF64(f) => f.into_f64(),
            // NOTE: Converting to a number should give us a nice error message.
            _ => to_number(agent, self, gc)?.into_f64_(agent),
        })
    }

    pub(crate) fn hash<H, A>(self, arena: &A, hasher: &mut H)
    where
        H: Hasher,
        A: PrimitiveHeapAccess,
    {
        let discriminant = core::mem::discriminant(&self);
        match self {
            Value::Undefined => discriminant.hash(hasher),
            Value::Null => discriminant.hash(hasher),
            Value::Boolean(data) => {
                discriminant.hash(hasher);
                data.hash(hasher);
            }
            Value::String(data) => {
                // Skip discriminant hashing in strings
                data.get(arena).data.hash(hasher);
            }
            Value::SmallString(data) => {
                data.as_wtf8().hash(hasher);
            }
            Value::Symbol(data) => {
                discriminant.hash(hasher);
                data.get_index().hash(hasher);
            }
            Value::Number(data) => {
                // Skip discriminant hashing in numbers
                data.get(arena).to_bits().hash(hasher);
            }
            Value::Integer(data) => {
                data.into_i64().hash(hasher);
            }
            Value::SmallF64(data) => {
                data.into_f64().to_bits().hash(hasher);
            }
            Value::BigInt(data) => {
                // Skip dsciriminant hashing in bigint numbers
                data.get(arena).hash(hasher);
            }
            Value::SmallBigInt(data) => {
                data.into_i64().hash(hasher);
            }
            _ => Object::try_from(self).unwrap().hash(hasher),
        };
    }

    pub(crate) fn try_hash<H>(self, hasher: &mut H) -> Result<(), ()>
    where
        H: Hasher,
    {
        let discriminant = core::mem::discriminant(&self);
        match self {
            Value::String(_) | Value::Number(_) | Value::BigInt(_) => {
                // These values need Agent access to hash.
                return Err(());
            }
            // All other types can be hashed on the stack.
            Value::Undefined => discriminant.hash(hasher),
            Value::Null => discriminant.hash(hasher),
            Value::Boolean(data) => {
                discriminant.hash(hasher);
                data.hash(hasher);
            }
            Value::SmallString(data) => {
                data.to_string_lossy().hash(hasher);
            }
            Value::Symbol(data) => {
                discriminant.hash(hasher);
                data.get_index().hash(hasher);
            }
            Value::Integer(data) => {
                data.into_i64().hash(hasher);
            }
            Value::SmallF64(data) => {
                data.into_f64().to_bits().hash(hasher);
            }
            Value::SmallBigInt(data) => {
                data.into_i64().hash(hasher);
            }
            _ => Object::try_from(self).unwrap().hash(hasher),
        }
        Ok(())
    }
}

bindable_handle!(Value);

impl<'a, T> From<Option<T>> for Value<'a>
where
    T: Into<Value<'a>>,
{
    fn from(value: Option<T>) -> Self {
        value.map_or(Value::Undefined, |v| v.into())
    }
}

impl TryFrom<&str> for Value<'_> {
    type Error = ();
    fn try_from(value: &str) -> Result<Self, ()> {
        if let Ok(data) = value.try_into() {
            Ok(Value::SmallString(data))
        } else {
            Err(())
        }
    }
}

impl TryFrom<f64> for Value<'_> {
    type Error = ();
    fn try_from(value: f64) -> Result<Self, ()> {
        Number::try_from(value).map(|v| v.into())
    }
}

impl From<f32> for Value<'_> {
    fn from(value: f32) -> Self {
        Value::SmallF64(SmallF64::from(value))
    }
}

impl TryFrom<i64> for Value<'_> {
    type Error = ();
    fn try_from(value: i64) -> Result<Self, ()> {
        Ok(Value::Integer(SmallInteger::try_from(value)?))
    }
}

macro_rules! impl_value_from_n {
    ($size: ty) => {
        impl From<$size> for Value<'_> {
            fn from(value: $size) -> Self {
                Value::Integer(SmallInteger::from(value))
            }
        }
    };
}

impl_value_from_n!(u8);
impl_value_from_n!(i8);
impl_value_from_n!(u16);
impl_value_from_n!(i16);
impl_value_from_n!(u32);
impl_value_from_n!(i32);

impl Rootable for Value<'_> {
    type RootRepr = ValueRootRepr;

    fn to_root_repr(value: Self) -> Result<Self::RootRepr, HeapRootData> {
        match value {
            Self::Undefined => Ok(Self::RootRepr::Undefined),
            Self::Null => Ok(Self::RootRepr::Null),
            Self::Boolean(bool) => Ok(Self::RootRepr::Boolean(bool)),
            Self::String(heap_string) => Err(HeapRootData::from(heap_string)),
            Self::SmallString(small_string) => Ok(Self::RootRepr::SmallString(small_string)),
            Self::Symbol(symbol) => {
                if let Ok(s) = WellKnownSymbols::try_from(symbol) {
                    Ok(ValueRootRepr::Symbol(s))
                } else {
                    Err(HeapRootData::try_from(symbol).unwrap())
                }
            }
            Self::Number(heap_number) => Err(HeapRootData::from(heap_number)),
            Self::Integer(small_integer) => Ok(Self::RootRepr::Integer(small_integer)),
            Self::SmallF64(small_f64) => Ok(Self::RootRepr::SmallF64(small_f64)),
            Self::BigInt(heap_big_int) => Err(HeapRootData::from(heap_big_int)),
            Self::SmallBigInt(small_big_int) => Ok(Self::RootRepr::SmallBigInt(small_big_int)),
            Self::Object(ordinary_object) => Err(HeapRootData::from(ordinary_object)),
            Self::BoundFunction(bound_function) => Err(HeapRootData::from(bound_function)),
            Self::BuiltinFunction(builtin_function) => Err(HeapRootData::from(builtin_function)),
            Self::ECMAScriptFunction(ecmascript_function) => {
                Err(HeapRootData::from(ecmascript_function))
            }
            Self::BuiltinConstructorFunction(builtin_constructor_function) => {
                Err(HeapRootData::from(builtin_constructor_function))
            }
            Self::BuiltinPromiseResolvingFunction(builtin_promise_resolving_function) => {
                Err(HeapRootData::from(builtin_promise_resolving_function))
            }
            Self::BuiltinPromiseFinallyFunction(builtin_promise_finally_function) => {
                Err(HeapRootData::from(builtin_promise_finally_function))
            }
            Self::BuiltinProxyRevokerFunction => Err(HeapRootData::BuiltinProxyRevokerFunction),
            Self::PrimitiveObject(primitive_object) => Err(HeapRootData::from(primitive_object)),
            Self::Arguments(ordinary_object) => Err(HeapRootData::from(ordinary_object)),
            Self::Array(array) => Err(HeapRootData::from(array)),
            #[cfg(feature = "date")]
            Self::Date(date) => Err(HeapRootData::from(date)),
            #[cfg(feature = "temporal")]
            Self::Instant(instant) => Err(HeapRootData::from(instant)),
            #[cfg(feature = "temporal")]
            Self::Duration(duration) => Err(HeapRootData::from(duration)),
            #[cfg(feature = "temporal")]
            Self::PlainTime(plain_time) => Err(HeapRootData::from(plain_time)),
            Self::Error(error) => Err(HeapRootData::from(error)),
            Self::FinalizationRegistry(finalization_registry) => {
                Err(HeapRootData::from(finalization_registry))
            }
            Self::Map(map) => Err(HeapRootData::from(map)),
            Self::Promise(promise) => Err(HeapRootData::from(promise)),
            Self::Proxy(proxy) => Err(HeapRootData::from(proxy)),
            #[cfg(feature = "regexp")]
            Self::RegExp(reg_exp) => Err(HeapRootData::from(reg_exp)),
            #[cfg(feature = "set")]
            Self::Set(set) => Err(HeapRootData::from(set)),
            #[cfg(feature = "weak-refs")]
            Self::WeakMap(weak_map) => Err(HeapRootData::from(weak_map)),
            #[cfg(feature = "weak-refs")]
            Self::WeakRef(weak_ref) => Err(HeapRootData::from(weak_ref)),
            #[cfg(feature = "weak-refs")]
            Self::WeakSet(weak_set) => Err(HeapRootData::from(weak_set)),
            #[cfg(feature = "array-buffer")]
            Self::ArrayBuffer(ab) => Err(HeapRootData::from(ab)),
            #[cfg(feature = "array-buffer")]
            Self::DataView(dv) => Err(HeapRootData::from(dv)),
            #[cfg(feature = "array-buffer")]
            Self::Int8Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::Uint8Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::Uint8ClampedArray(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::Int16Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::Uint16Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::Int32Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::Uint32Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "proposal-float16array")]
            Self::Float16Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::Float32Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::BigInt64Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::BigUint64Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "array-buffer")]
            Self::Float64Array(ta) => Err(HeapRootData::from(ta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedArrayBuffer(sab) => Err(HeapRootData::from(sab)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedDataView(sdv) => Err(HeapRootData::from(sdv)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedInt8Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint8Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint8ClampedArray(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedInt16Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint16Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedInt32Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint32Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(all(feature = "proposal-float16array", feature = "shared-array-buffer"))]
            Self::SharedFloat16Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedFloat32Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedBigInt64Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedBigUint64Array(sta) => Err(HeapRootData::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedFloat64Array(sta) => Err(HeapRootData::from(sta)),
            Self::AsyncGenerator(r#gen) => Err(HeapRootData::from(r#gen)),

            Self::ArrayIterator(array_iterator) => Err(HeapRootData::from(array_iterator)),
            #[cfg(feature = "set")]
            Self::SetIterator(set_iterator) => Err(HeapRootData::from(set_iterator)),
            Self::MapIterator(map_iterator) => Err(HeapRootData::from(map_iterator)),
            Self::Generator(generator) => Err(HeapRootData::from(generator)),
            Self::StringIterator(generator) => Err(HeapRootData::from(generator)),
            #[cfg(feature = "regexp")]
            Self::RegExpStringIterator(data) => Err(HeapRootData::from(data)),
            Self::Module(module) => Err(HeapRootData::from(module)),
            Self::EmbedderObject(embedder_object) => Err(HeapRootData::from(embedder_object)),
        }
    }

    fn from_root_repr(value: &Self::RootRepr) -> Result<Self, HeapRootRef> {
        match *value {
            Self::RootRepr::Undefined => Ok(Self::Undefined),
            Self::RootRepr::Null => Ok(Self::Null),
            Self::RootRepr::Boolean(bool) => Ok(Self::Boolean(bool)),
            Self::RootRepr::SmallString(small_string) => Ok(Self::SmallString(small_string)),
            Self::RootRepr::Symbol(s) => Ok(Self::Symbol(s.into())),
            Self::RootRepr::Integer(small_integer) => Ok(Self::Integer(small_integer)),
            Self::RootRepr::SmallF64(small_f64) => Ok(Self::SmallF64(small_f64)),
            Self::RootRepr::SmallBigInt(small_big_int) => Ok(Self::SmallBigInt(small_big_int)),
            Self::RootRepr::HeapRef(heap_root_ref) => Err(heap_root_ref),
        }
    }

    #[inline]
    fn from_heap_ref(heap_ref: HeapRootRef) -> Self::RootRepr {
        Self::RootRepr::HeapRef(heap_ref)
    }

    fn from_heap_data(heap_data: HeapRootData) -> Option<Self> {
        match heap_data {
            HeapRootData::Empty => None,
            HeapRootData::String(s) => Some(Self::from(s)),
            HeapRootData::Symbol(s) => Some(Self::from(s)),
            HeapRootData::Number(n) => Some(Self::from(n)),
            HeapRootData::BigInt(b) => Some(Self::from(b)),
            HeapRootData::Object(o) => Some(Self::from(o)),
            HeapRootData::BoundFunction(f) => Some(Self::from(f)),
            HeapRootData::BuiltinFunction(f) => Some(Self::from(f)),
            HeapRootData::ECMAScriptFunction(f) => Some(Self::from(f)),
            HeapRootData::BuiltinConstructorFunction(f) => Some(Self::from(f)),
            HeapRootData::BuiltinPromiseResolvingFunction(f) => Some(Self::from(f)),
            HeapRootData::BuiltinPromiseFinallyFunction(f) => Some(Self::from(f)),
            HeapRootData::BuiltinProxyRevokerFunction => Some(Self::BuiltinProxyRevokerFunction),
            HeapRootData::PrimitiveObject(o) => Some(Self::from(o)),
            HeapRootData::Arguments(o) => Some(Self::from(o)),
            HeapRootData::Array(o) => Some(Self::from(o)),
            #[cfg(feature = "date")]
            HeapRootData::Date(o) => Some(Self::from(o)),
            #[cfg(feature = "temporal")]
            HeapRootData::Instant(o) => Some(Self::from(o)),
            #[cfg(feature = "temporal")]
            HeapRootData::Duration(o) => Some(Self::from(o)),
            #[cfg(feature = "temporal")]
            HeapRootData::PlainTime(o) => Some(Self::from(o)),
            HeapRootData::Error(o) => Some(Self::from(o)),
            HeapRootData::FinalizationRegistry(o) => Some(Self::from(o)),
            HeapRootData::Map(o) => Some(Self::from(o)),
            HeapRootData::Promise(o) => Some(Self::from(o)),
            HeapRootData::Proxy(o) => Some(Self::from(o)),
            #[cfg(feature = "regexp")]
            HeapRootData::RegExp(o) => Some(Self::from(o)),
            #[cfg(feature = "set")]
            HeapRootData::Set(o) => Some(Self::from(o)),
            #[cfg(feature = "weak-refs")]
            HeapRootData::WeakMap(o) => Some(Self::from(o)),
            #[cfg(feature = "weak-refs")]
            HeapRootData::WeakRef(o) => Some(Self::from(o)),
            #[cfg(feature = "weak-refs")]
            HeapRootData::WeakSet(o) => Some(Self::from(o)),

            #[cfg(feature = "array-buffer")]
            HeapRootData::ArrayBuffer(ab) => Some(Self::from(ab)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::DataView(dv) => Some(Self::from(dv)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::Int8Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::Uint8Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::Uint8ClampedArray(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::Int16Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::Uint16Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::Int32Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::Uint32Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::BigInt64Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::BigUint64Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "proposal-float16array")]
            HeapRootData::Float16Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::Float32Array(ta) => Some(Self::from(ta)),
            #[cfg(feature = "array-buffer")]
            HeapRootData::Float64Array(ta) => Some(Self::from(ta)),

            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedArrayBuffer(sab) => Some(Self::from(sab)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedDataView(sdv) => Some(Self::from(sdv)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedInt8Array(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedUint8Array(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedUint8ClampedArray(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedInt16Array(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedUint16Array(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedInt32Array(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedUint32Array(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedBigInt64Array(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedBigUint64Array(sta) => Some(Self::from(sta)),
            #[cfg(all(feature = "proposal-float16array", feature = "shared-array-buffer"))]
            HeapRootData::SharedFloat16Array(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedFloat32Array(sta) => Some(Self::from(sta)),
            #[cfg(feature = "shared-array-buffer")]
            HeapRootData::SharedFloat64Array(sta) => Some(Self::from(sta)),

            HeapRootData::AsyncGenerator(r#gen) => Some(Self::from(r#gen)),

            HeapRootData::ArrayIterator(array_iterator) => Some(Self::from(array_iterator)),
            #[cfg(feature = "set")]
            HeapRootData::SetIterator(set_iterator) => Some(Self::from(set_iterator)),
            HeapRootData::MapIterator(map_iterator) => Some(Self::from(map_iterator)),
            HeapRootData::StringIterator(generator) => Some(Self::from(generator)),
            #[cfg(feature = "regexp")]
            HeapRootData::RegExpStringIterator(generator) => Some(Self::from(generator)),
            HeapRootData::Generator(generator) => Some(Self::from(generator)),
            HeapRootData::Module(module) => Some(Self::from(module)),
            HeapRootData::EmbedderObject(embedder_object) => Some(Self::from(embedder_object)),
            HeapRootData::Executable(_)
            | HeapRootData::Realm(_)
            | HeapRootData::Script(_)
            | HeapRootData::SourceCode(_)
            | HeapRootData::SourceTextModule(_)
            | HeapRootData::SyntheticModule(_)
            | HeapRootData::AwaitReaction(_)
            | HeapRootData::PromiseReaction(_)
            | HeapRootData::PromiseGroup(_)
            | HeapRootData::DeclarativeEnvironment(_)
            | HeapRootData::FunctionEnvironment(_)
            | HeapRootData::GlobalEnvironment(_)
            | HeapRootData::ModuleEnvironment(_)
            | HeapRootData::ObjectEnvironment(_)
            | HeapRootData::PrivateEnvironment(_)
            | HeapRootData::PropertyLookupCache(_) => None,
            // Note: Do not use _ => Err(()) to make sure any added
            // HeapRootData Value variants cause compile errors if not handled.
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(u8)]
pub(crate) enum ValueRootRepr {
    Undefined = UNDEFINED_DISCRIMINANT,
    Null = NULL_DISCRIMINANT,
    Boolean(bool) = BOOLEAN_DISCRIMINANT,
    SmallString(SmallString) = SMALL_STRING_DISCRIMINANT,
    Symbol(WellKnownSymbols) = SYMBOL_DISCRIMINANT,
    Integer(SmallInteger) = INTEGER_DISCRIMINANT,
    SmallF64(SmallF64) = FLOAT_DISCRIMINANT,
    SmallBigInt(SmallBigInt) = SMALL_BIGINT_DISCRIMINANT,
    HeapRef(HeapRootRef) = 0x80,
}

impl HeapMarkAndSweep for Value<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        match self {
            Self::Undefined
            | Self::Null
            | Self::Boolean(_)
            | Self::SmallString(_)
            | Self::Integer(_)
            | Self::SmallF64(_)
            | Self::SmallBigInt(_) => {
                // Stack values: Nothing to mark
            }
            Self::String(data) => data.mark_values(queues),
            Self::Symbol(data) => data.mark_values(queues),
            Self::Number(data) => data.mark_values(queues),
            Self::BigInt(data) => data.mark_values(queues),
            Self::Object(data) => data.mark_values(queues),
            Self::Array(data) => data.mark_values(queues),
            #[cfg(feature = "date")]
            Self::Date(dv) => dv.mark_values(queues),
            #[cfg(feature = "temporal")]
            Self::Instant(data) => data.mark_values(queues),
            #[cfg(feature = "temporal")]
            Self::Duration(data) => data.mark_values(queues),
            #[cfg(feature = "temporal")]
            Self::PlainTime(data) => data.mark_values(queues),
            Self::Error(data) => data.mark_values(queues),
            Self::BoundFunction(data) => data.mark_values(queues),
            Self::BuiltinFunction(data) => data.mark_values(queues),
            Self::ECMAScriptFunction(data) => data.mark_values(queues),
            #[cfg(feature = "regexp")]
            Self::RegExp(data) => data.mark_values(queues),
            Self::PrimitiveObject(data) => data.mark_values(queues),
            Self::Arguments(data) => data.mark_values(queues),
            Self::FinalizationRegistry(data) => data.mark_values(queues),
            Self::Map(data) => data.mark_values(queues),
            Self::Proxy(data) => data.mark_values(queues),
            Self::Promise(data) => data.mark_values(queues),
            #[cfg(feature = "set")]
            Self::Set(data) => data.mark_values(queues),
            #[cfg(feature = "weak-refs")]
            Self::WeakMap(data) => data.mark_values(queues),
            #[cfg(feature = "weak-refs")]
            Self::WeakRef(data) => data.mark_values(queues),
            #[cfg(feature = "weak-refs")]
            Self::WeakSet(data) => data.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::ArrayBuffer(ab) => ab.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::DataView(data) => data.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::Int8Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::Uint8Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::Uint8ClampedArray(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::Int16Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::Uint16Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::Int32Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::Uint32Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::BigInt64Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::BigUint64Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "proposal-float16array")]
            Self::Float16Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::Float32Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "array-buffer")]
            Self::Float64Array(ta) => ta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedArrayBuffer(data) => data.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedDataView(dv) => dv.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedInt8Array(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint8Array(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint8ClampedArray(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedInt16Array(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint16Array(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedInt32Array(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint32Array(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedBigInt64Array(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedBigUint64Array(sta) => sta.mark_values(queues),
            #[cfg(all(feature = "proposal-float16array", feature = "shared-array-buffer"))]
            Self::SharedFloat16Array(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedFloat32Array(sta) => sta.mark_values(queues),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedFloat64Array(sta) => sta.mark_values(queues),
            Self::BuiltinConstructorFunction(data) => data.mark_values(queues),
            Self::BuiltinPromiseResolvingFunction(data) => data.mark_values(queues),
            Self::BuiltinPromiseFinallyFunction(data) => data.mark_values(queues),
            Self::BuiltinProxyRevokerFunction => todo!(),
            Self::AsyncGenerator(data) => data.mark_values(queues),
            Self::ArrayIterator(data) => data.mark_values(queues),
            #[cfg(feature = "set")]
            Self::SetIterator(data) => data.mark_values(queues),
            Self::MapIterator(data) => data.mark_values(queues),
            Self::StringIterator(data) => data.mark_values(queues),
            #[cfg(feature = "regexp")]
            Self::RegExpStringIterator(data) => data.mark_values(queues),
            Self::Generator(data) => data.mark_values(queues),
            Self::Module(data) => data.mark_values(queues),
            Self::EmbedderObject(data) => data.mark_values(queues),
        }
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        match self {
            Self::Undefined
            | Self::Null
            | Self::Boolean(_)
            | Self::SmallString(_)
            | Self::Integer(_)
            | Self::SmallF64(_)
            | Self::SmallBigInt(_) => {
                // Stack values: Nothing to sweep
            }
            Self::String(data) => data.sweep_values(compactions),
            Self::Symbol(data) => data.sweep_values(compactions),
            Self::Number(data) => data.sweep_values(compactions),
            Self::BigInt(data) => data.sweep_values(compactions),
            Self::Object(data) => data.sweep_values(compactions),
            Self::Array(data) => data.sweep_values(compactions),
            #[cfg(feature = "date")]
            Self::Date(data) => data.sweep_values(compactions),
            #[cfg(feature = "temporal")]
            Self::Instant(data) => data.sweep_values(compactions),
            #[cfg(feature = "temporal")]
            Self::Duration(data) => data.sweep_values(compactions),
            #[cfg(feature = "temporal")]
            Self::PlainTime(data) => data.sweep_values(compactions),
            Self::Error(data) => data.sweep_values(compactions),
            Self::BoundFunction(data) => data.sweep_values(compactions),
            Self::BuiltinFunction(data) => data.sweep_values(compactions),
            Self::ECMAScriptFunction(data) => data.sweep_values(compactions),
            #[cfg(feature = "regexp")]
            Self::RegExp(data) => data.sweep_values(compactions),
            Self::PrimitiveObject(data) => data.sweep_values(compactions),
            Self::Arguments(data) => data.sweep_values(compactions),
            Self::FinalizationRegistry(data) => data.sweep_values(compactions),
            Self::Map(data) => data.sweep_values(compactions),
            Self::Proxy(data) => data.sweep_values(compactions),
            Self::Promise(data) => data.sweep_values(compactions),
            #[cfg(feature = "set")]
            Self::Set(data) => data.sweep_values(compactions),
            #[cfg(feature = "weak-refs")]
            Self::WeakMap(data) => data.sweep_values(compactions),
            #[cfg(feature = "weak-refs")]
            Self::WeakRef(data) => data.sweep_values(compactions),
            #[cfg(feature = "weak-refs")]
            Self::WeakSet(data) => data.sweep_values(compactions),

            #[cfg(feature = "array-buffer")]
            Self::ArrayBuffer(ab) => ab.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::DataView(data) => data.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::Int8Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::Uint8Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::Uint8ClampedArray(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::Int16Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::Uint16Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::Int32Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::Uint32Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::BigInt64Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::BigUint64Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "proposal-float16array")]
            Self::Float16Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::Float32Array(ta) => ta.sweep_values(compactions),
            #[cfg(feature = "array-buffer")]
            Self::Float64Array(ta) => ta.sweep_values(compactions),

            #[cfg(feature = "shared-array-buffer")]
            Self::SharedArrayBuffer(data) => data.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedDataView(dv) => dv.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedInt8Array(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint8Array(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint8ClampedArray(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedInt16Array(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint16Array(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedInt32Array(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedUint32Array(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedBigInt64Array(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedBigUint64Array(sta) => sta.sweep_values(compactions),
            #[cfg(all(feature = "proposal-float16array", feature = "shared-array-buffer"))]
            Self::SharedFloat16Array(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedFloat32Array(sta) => sta.sweep_values(compactions),
            #[cfg(feature = "shared-array-buffer")]
            Self::SharedFloat64Array(sta) => sta.sweep_values(compactions),

            Self::BuiltinConstructorFunction(data) => data.sweep_values(compactions),
            Self::BuiltinPromiseResolvingFunction(data) => data.sweep_values(compactions),
            Self::BuiltinPromiseFinallyFunction(data) => data.sweep_values(compactions),
            Self::BuiltinProxyRevokerFunction => todo!(),
            Self::AsyncGenerator(data) => data.sweep_values(compactions),
            Self::ArrayIterator(data) => data.sweep_values(compactions),
            #[cfg(feature = "set")]
            Self::SetIterator(data) => data.sweep_values(compactions),
            Self::MapIterator(data) => data.sweep_values(compactions),
            Self::StringIterator(data) => data.sweep_values(compactions),
            #[cfg(feature = "regexp")]
            Self::RegExpStringIterator(data) => data.sweep_values(compactions),
            Self::Generator(data) => data.sweep_values(compactions),
            Self::Module(data) => data.sweep_values(compactions),
            Self::EmbedderObject(data) => data.sweep_values(compactions),
        }
    }
}

fn map_object_to_static_string_repr(value: Value) -> String<'static> {
    match Object::try_from(value).unwrap() {
        Object::BoundFunction(_)
        | Object::BuiltinFunction(_)
        | Object::ECMAScriptFunction(_)
        | Object::BuiltinConstructorFunction(_)
        | Object::BuiltinPromiseResolvingFunction(_)
        | Object::BuiltinPromiseFinallyFunction(_)
        | Object::BuiltinProxyRevokerFunction => BUILTIN_STRING_MEMORY._object_Function_,
        Object::Arguments(_) => BUILTIN_STRING_MEMORY._object_Arguments_,
        Object::Array(_) => BUILTIN_STRING_MEMORY._object_Array_,
        Object::Error(_) => BUILTIN_STRING_MEMORY._object_Error_,
        #[cfg(feature = "regexp")]
        Object::RegExp(_) => BUILTIN_STRING_MEMORY._object_RegExp_,
        #[cfg(feature = "regexp")]
        Object::RegExpStringIterator(_) => BUILTIN_STRING_MEMORY._object_Object_,
        Object::Module(_) => BUILTIN_STRING_MEMORY._object_Module_,
        #[cfg(feature = "array-buffer")]
        Object::ArrayBuffer(_)
        | Object::DataView(_)
        | Object::Int8Array(_)
        | Object::Uint8Array(_)
        | Object::Uint8ClampedArray(_)
        | Object::Int16Array(_)
        | Object::Uint16Array(_)
        | Object::Int32Array(_)
        | Object::Uint32Array(_)
        | Object::BigInt64Array(_)
        | Object::BigUint64Array(_)
        | Object::Float32Array(_)
        | Object::Float64Array(_) => BUILTIN_STRING_MEMORY._object_Object_,
        #[cfg(feature = "proposal-float16array")]
        Object::Float16Array(_) => BUILTIN_STRING_MEMORY._object_Object_,
        #[cfg(feature = "shared-array-buffer")]
        Object::SharedArrayBuffer(_)
        | Object::SharedDataView(_)
        | Object::SharedInt8Array(_)
        | Object::SharedUint8Array(_)
        | Object::SharedUint8ClampedArray(_)
        | Object::SharedInt16Array(_)
        | Object::SharedUint16Array(_)
        | Object::SharedInt32Array(_)
        | Object::SharedUint32Array(_)
        | Object::SharedBigInt64Array(_)
        | Object::SharedBigUint64Array(_)
        | Object::SharedFloat32Array(_)
        | Object::SharedFloat64Array(_) => BUILTIN_STRING_MEMORY._object_Object_,
        #[cfg(all(feature = "proposal-float16array", feature = "shared-array-buffer"))]
        Object::SharedFloat16Array(_) => BUILTIN_STRING_MEMORY._object_Object_,
        #[cfg(feature = "date")]
        Object::Date(_) => BUILTIN_STRING_MEMORY._object_Object_,
        #[cfg(feature = "temporal")]
        Object::Instant(_) => BUILTIN_STRING_MEMORY._object_Object_,
        #[cfg(feature = "temporal")]
        Object::Duration(_) => BUILTIN_STRING_MEMORY._object_Object_,
        #[cfg(feature = "temporal")]
        Object::PlainTime(_) => BUILTIN_STRING_MEMORY._object_Object_,
        #[cfg(feature = "set")]
        Object::Set(_) | Object::SetIterator(_) => BUILTIN_STRING_MEMORY._object_Object_,
        #[cfg(feature = "weak-refs")]
        Object::WeakMap(_) | Object::WeakRef(_) | Object::WeakSet(_) => {
            BUILTIN_STRING_MEMORY._object_Object_
        }
        Object::Object(_)
        | Object::PrimitiveObject(_)
        | Object::FinalizationRegistry(_)
        | Object::Map(_)
        | Object::Promise(_)
        | Object::Proxy(_)
        | Object::AsyncGenerator(_)
        | Object::ArrayIterator(_)
        | Object::MapIterator(_)
        | Object::StringIterator(_)
        | Object::Generator(_)
        | Object::EmbedderObject(_) => BUILTIN_STRING_MEMORY._object_Object_,
    }
}

macro_rules! value_handle {
    ($name: tt) => {
        crate::ecmascript::types::value_handle!($name, $name);
    };
    ($name: ident, $variant: ident) => {
        crate::heap::index_handle!($name, $variant);

        impl<'a> From<$name<'a>> for crate::ecmascript::types::Value<'a> {
            #[inline(always)]
            fn from(value: $name<'a>) -> Self {
                Self::$variant(value)
            }
        }

        impl<'a> TryFrom<crate::ecmascript::types::Value<'a>> for $name<'a> {
            type Error = ();

            #[inline]
            fn try_from(value: crate::ecmascript::types::Value<'a>) -> Result<Self, Self::Error> {
                match value {
                    crate::ecmascript::types::Value::$variant(data) => Ok(data),
                    _ => Err(()),
                }
            }
        }
    };
}
pub(crate) use value_handle;
