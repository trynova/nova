// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! SourceCode is a Nova-engine specific concept to capture and keep any
//! `eval(source)` source strings alive after the eval call for the case where
//! that the eval call defines functions. Those functions will refer to the
//! SourceCode for their function source text.

use core::fmt::Debug;

use oxc_allocator::Allocator;
use oxc_ast::ast;
use oxc_diagnostics::OxcDiagnostic;
use oxc_parser::{Parser, ParserReturn};
use oxc_semantic::{AstNodes, Scoping, SemanticBuilder, SemanticBuilderReturn};
use oxc_span::SourceType;

use crate::{
    ecmascript::{HeapString, String, execution::Agent},
    engine::{Bindable, NoGcScope, bindable_handle},
    heap::{
        ArenaAccess, BaseIndex, CompactionLists, CreateHeapData, Heap, HeapIndexHandle,
        HeapMarkAndSweep, WorkQueues, arena_vec_access, index_handle,
    },
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(crate) struct SourceCode<'a>(BaseIndex<'a, SourceCodeHeapData<'static>>);
index_handle!(SourceCode);
arena_vec_access!(SourceCode, 'a, SourceCodeHeapData, source_codes);

impl core::fmt::Debug for SourceCode<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SourceCode({:?})", self.0.get_index_u32())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceCodeType {
    Eval { direct: bool, strict: bool },
    Script { strict: bool },
    Module,
}

impl SourceCodeType {
    fn is_strict(&self) -> bool {
        match self {
            SourceCodeType::Eval { strict, .. } | SourceCodeType::Script { strict } => *strict,
            SourceCodeType::Module => true,
        }
    }
}

#[derive(Debug)]
pub(crate) struct ParseResult<'a> {
    pub(crate) source_code: SourceCode<'a>,
    pub(crate) body: &'a [ast::Statement<'a>],
    pub(crate) directives: &'a [ast::Directive<'a>],
    pub(crate) is_strict: bool,
}

impl<'a> SourceCode<'a> {
    /// Parses the given source string as JavaScript code and returns the parsed
    /// result and a SourceCode heap reference.
    ///
    /// ### Program lifetime
    ///
    /// The Program is a structure containing references to the SourceCode's
    /// internal bump allocator memory, and to the source code String's heap
    /// allocated data (if the source code was not heap allocated, it is forced
    /// onto the heap). The SourceCode's heap data keeps a reference to the
    /// source code String, keeping it from being garbage collected while the
    /// SourceCode lives. The bump allocator lives as long as the SourceCode
    /// lives, meaning that the caller must ensure that the Program is not used
    /// after the SourceCode is garbage collected.
    ///
    /// In general, this means either not retaining the Program past a garbage
    /// collection safepoint, or keeping the SourceCode reference alive for as
    /// long as the Program is referenced.
    pub(crate) unsafe fn parse_source(
        agent: &mut Agent,
        source: String,
        source_type: SourceCodeType,
        #[cfg(feature = "typescript")] typescript: bool,
        gc: NoGcScope<'a, '_>,
    ) -> Result<ParseResult<'a>, Vec<OxcDiagnostic>> {
        #[cfg(not(feature = "typescript"))]
        let typescript = false;
        // If the source code is not a heap string, pad it with whitespace and
        // allocate it on the heap. This makes it safe (for some definition of
        // "safe") for the any functions created referring to this source code
        // to keep references to the string buffer.
        let (source, source_text) = match source {
            String::String(source) => {
                match source.to_string_lossy(agent) {
                    std::borrow::Cow::Borrowed(source_text) => {
                        // Source text is a valid heap-allocated UTF-8 string.
                        // SAFETY: Caller guarantees to keep SourceCode from
                        // being garbage collected until the parsed Program is
                        // dropped. Thus the source text is kept from garbage
                        // collection.
                        (source.unbind(), unsafe {
                            core::mem::transmute::<&str, &'static str>(source_text)
                        })
                    }
                    std::borrow::Cow::Owned(string) => {
                        // Source text is invalid UTF-8 and needed to be copied.
                        let String::String(source) = String::from_string(agent, string, gc) else {
                            unreachable!()
                        };
                        // SAFETY: Allocating a String into the heap cannot turn
                        // it into non-UTF-8.
                        let source_text = unsafe { source.as_str(agent).unwrap_unchecked() };
                        // SAFETY: Caller guarantees to keep SourceCode from
                        // being garbage collected until the parsed Program is
                        // dropped. Thus the source text is kept from garbage
                        // collection.
                        (source.unbind(), unsafe {
                            core::mem::transmute::<&str, &'static str>(source_text)
                        })
                    }
                }
            }
            String::SmallString(source) => {
                // Add 10 whitespace bytes to the end of the eval string. This
                // should guarantee that the string gets heap-allocated.
                let original_length = source.len();
                let data = format!("{}          ", source.to_string_lossy());
                let source = String::from_string(agent, data, gc);
                let String::String(source) = source else {
                    unreachable!()
                };
                // SAFETY: Allocating a String into the heap cannot turn it into
                // non-UTF-8.
                let source_text = unsafe { source.as_str(agent).unwrap_unchecked() };
                // SAFETY: Caller guarantees to keep SourceCode from being
                // garbage collected until the parsed Program is dropped. Thus
                // the source text is kept from garbage collection.
                let source_text =
                    unsafe { core::mem::transmute::<&str, &'static str>(source_text) };
                // Slice the source text back to the original length so that the
                // whitespace we added doesn't get fed to the parser: It
                // shouldn't need it.
                let source_text = &source_text[..original_length];
                (source, source_text)
            }
        };

        let mut allocator = Allocator::new();

        let parser_result = match source_type {
            SourceCodeType::Script { strict } | SourceCodeType::Eval { strict, .. } => {
                // Potentially strict script! We first parse and syntax check
                // this as a normal script, which checks that the code contains
                // no module declarations or TLA. If that passes and we're
                // strict, then we parse the script as a module which sets
                // strict mode on.
                let source_type = SourceType::script().with_typescript(typescript);
                let sloppy_result = Parser::new(&allocator, source_text, source_type).parse();
                if strict {
                    let ParserReturn {
                        errors: sloppy_errors,
                        program: sloppy_program,
                        panicked,
                        ..
                    } = sloppy_result;
                    if panicked {
                        return Err(sloppy_errors);
                    }
                    let SemanticBuilderReturn {
                        errors: sloppy_errors,
                        ..
                    } = SemanticBuilder::new()
                        .with_check_syntax_error(true)
                        .build(&sloppy_program);

                    if !sloppy_errors.is_empty() {
                        return Err(sloppy_errors);
                    }

                    let old_capacity = allocator.capacity();
                    // Reset the allocator; we don't need the sloppy program
                    // anymore.
                    allocator.reset();
                    if (old_capacity / 2) > allocator.capacity() {
                        // If we more than halved the capacity of the allocator
                        // by resetting it, we'll reallocate the whole thing to
                        // old capacity.
                        let _ = core::mem::replace(
                            &mut allocator,
                            Allocator::with_capacity(old_capacity),
                        );
                    }

                    let source_type = SourceType::mjs().with_typescript(typescript);
                    let strict_result = Parser::new(&allocator, source_text, source_type).parse();
                    if strict_result.panicked {
                        let errors = strict_result.errors;
                        return Err(errors);
                    }

                    strict_result
                } else {
                    sloppy_result
                }
            }
            SourceCodeType::Module => {
                let source_type = SourceType::mjs().with_typescript(typescript);
                Parser::new(&allocator, source_text, source_type).parse()
            }
        };

        let ParserReturn {
            errors, program, ..
        } = parser_result;

        if !errors.is_empty() {
            return Err(errors);
        }

        let SemanticBuilderReturn { errors, semantic } = SemanticBuilder::new()
            .with_check_syntax_error(true)
            .build(&program);

        if !errors.is_empty() {
            return Err(errors);
        }
        // Types are stripped, not compiled, so syntax that would need code
        // generated for it is rejected instead of silently doing nothing.
        #[cfg(feature = "typescript")]
        if typescript {
            let errors = non_erasable_typescript(semantic.nodes());
            if !errors.is_empty() {
                return Err(errors);
            }
        }

        let (scoping, nodes) = semantic.into_scoping_and_nodes();
        let is_strict = source_type.is_strict() || program.has_use_strict_directive();

        // SAFETY: Caller guarantees that they will drop the Program before
        // SourceCode can be garbage collected.
        let (body, directives) = unsafe {
            (
                core::mem::transmute::<&[oxc_ast::ast::Statement], &'a [oxc_ast::ast::Statement<'a>]>(
                    program.body.as_slice(),
                ),
                core::mem::transmute::<&[oxc_ast::ast::Directive], &'a [oxc_ast::ast::Directive<'a>]>(
                    program.directives.as_slice(),
                ),
            )
        };
        // SAFETY: AstNodes refers to the bump heap allocations of allocator. We
        // move allocator onto the heap together with nodes, making this
        // self-referential. The bump allocations are never moved or deallocated
        // until dropping the entire struct, at which point the "allocator"
        // field is dropped last.
        let nodes = unsafe { core::mem::transmute::<AstNodes, AstNodes<'static>>(nodes) };
        let source_code = agent.heap.create(SourceCodeHeapData {
            source: source.unbind(),
            scoping,
            nodes,
            allocator,
        });

        Ok(ParseResult {
            source_code,
            body,
            directives,
            is_strict,
        })
    }

    /// Manually drop a SourceCode.
    ///
    /// ## Safety
    ///
    /// The caller must guarantee that the SourceCode has not and will not be
    /// executed.
    ///
    /// ## Panics
    ///
    /// If the SourceCode was not the last SourceCode to be allocated.
    pub(crate) unsafe fn manually_drop(self, agent: &mut Agent) {
        agent.heap.alloc_counter = agent
            .heap
            .alloc_counter
            .saturating_sub(core::mem::size_of::<Option<SourceCodeHeapData<'static>>>());
        assert_eq!(self, SourceCode(BaseIndex::last(&agent.heap.source_codes)));
        agent.heap.source_codes.pop();
    }

    pub(crate) fn get_source_text(self, agent: &Agent) -> &str {
        // SAFETY: parse_source will always copy non-UTF-8 source texts into
        // well-formed UTF-8.
        unsafe {
            self.get(agent)
                .source
                .get(agent)
                .as_str()
                .unwrap_unchecked()
        }
    }

    /// Access the Scoping information of the SourceCode.
    pub(crate) fn get_scoping<'agent>(self, agent: &'agent Agent) -> &'agent Scoping
    where
        'a: 'agent,
    {
        &self.get(agent).scoping
    }

    /// Access the AstNodes information of the SourceCode.
    pub(crate) fn get_nodes<'agent>(self, agent: &'agent Agent) -> &'agent AstNodes<'a> {
        &self.get(agent).nodes
    }
}

pub(crate) struct SourceCodeHeapData<'a> {
    /// The source JavaScript string data the eval was called with. The string
    /// is known and required to be a HeapString because functions created
    /// in the eval call may keep references to the string data. If the eval
    /// string was small-string optimised and on the stack, then those
    /// references would necessarily and definitely be invalid.
    source: HeapString<'a>,
    scoping: Scoping,
    nodes: AstNodes<'static>,
    /// The arena that contains the parsed data of the eval source.
    #[expect(dead_code)]
    allocator: Allocator,
}

unsafe impl Send for SourceCodeHeapData<'_> {}

impl Debug for SourceCodeHeapData<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SourceCodeHeapData")
            .field("source", &self.source)
            .field("allocator", &"[binary data]")
            .finish()
    }
}

impl<'a> CreateHeapData<SourceCodeHeapData<'a>, SourceCode<'a>> for Heap {
    fn create(&mut self, data: SourceCodeHeapData<'a>) -> SourceCode<'a> {
        self.source_codes.push(data.unbind());
        self.alloc_counter += core::mem::size_of::<SourceCodeHeapData<'static>>();
        SourceCode(BaseIndex::last(&self.source_codes))
    }
}

bindable_handle!(SourceCodeHeapData);

impl HeapMarkAndSweep for SourceCodeHeapData<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            source,
            allocator: _,
            scoping: _,
            nodes: _,
        } = self;
        source.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            source,
            allocator: _,
            scoping: _,
            nodes: _,
        } = self;
        source.sweep_values(compactions);
    }
}

impl HeapMarkAndSweep for SourceCode<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.source_codes.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.source_codes.shift_index(&mut self.0);
    }
}

/// Errors for TypeScript syntax that has runtime behaviour and so can't just
/// be stripped. Enums are compiled natively and aren't reported.
#[cfg(feature = "typescript")]
fn non_erasable_typescript(nodes: &AstNodes) -> Vec<OxcDiagnostic> {
    use oxc_ast::{AstKind, ast::TSModuleDeclarationBody};
    use oxc_span::GetSpan;

    let mut errors = Vec::new();
    for node in nodes.iter() {
        let message = match node.kind() {
            AstKind::FormalParameter(param)
                if param.accessibility.is_some() || param.readonly || param.r#override =>
            {
                "TypeScript parameter properties are not supported, assign the field in the constructor instead"
            }
            AstKind::TSModuleDeclaration(module)
                if !module.declare
                    && matches!(
                        &module.body,
                        Some(TSModuleDeclarationBody::TSModuleBlock(block))
                            if !block.body.iter().all(|statement| statement.is_typescript_syntax())
                    ) =>
            {
                "TypeScript namespaces with runtime code are not supported"
            }
            AstKind::TSImportEqualsDeclaration(decl) if decl.import_kind.is_value() => {
                "TypeScript `import x = ...` is not supported"
            }
            AstKind::TSExportAssignment(_) => "TypeScript `export =` is not supported",
            _ => continue,
        };
        errors.push(OxcDiagnostic::error(message).with_label(node.kind().span()));
    }
    errors
}

#[cfg(test)]
mod test {
    use crate::{
        ecmascript::{
            Agent, AgentOptions, DefaultHostHooks, ParseResult, SourceCode, SourceCodeType, String,
            initialize_default_realm,
        },
        engine::GcScope,
    };

    #[test]
    fn script_with_imports() {
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let mut gc = GcScope::new(&mut gc, &mut scope);
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        initialize_default_realm(&mut agent, gc.reborrow());

        let source_text = String::from_static_str(&mut agent, "import 'foo';", gc.nogc());
        // SAFETY: tests.
        let errors = unsafe {
            SourceCode::parse_source(
                &mut agent,
                source_text,
                SourceCodeType::Script { strict: false },
                #[cfg(feature = "typescript")]
                false,
                gc.nogc(),
            )
        }
        .unwrap_err();

        assert!(!errors.is_empty());
    }

    #[test]
    fn strict_script_with_imports() {
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let mut gc = GcScope::new(&mut gc, &mut scope);
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        initialize_default_realm(&mut agent, gc.reborrow());

        let source_text = String::from_static_str(&mut agent, "import 'foo';", gc.nogc());
        // SAFETY: tests.
        let errors = unsafe {
            SourceCode::parse_source(
                &mut agent,
                source_text,
                SourceCodeType::Script { strict: true },
                #[cfg(feature = "typescript")]
                false,
                gc.nogc(),
            )
        }
        .unwrap_err();

        assert!(!errors.is_empty());
    }

    #[test]
    fn parse_and_realloc_source_codes_with_program() {
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let mut gc = GcScope::new(&mut gc, &mut scope);
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        initialize_default_realm(&mut agent, gc.reborrow());

        let source_text = String::from_static_str(&mut agent, "const foo = 3;", gc.nogc());
        // SAFETY: tests.
        let ParseResult { body, .. } = unsafe {
            SourceCode::parse_source(
                &mut agent,
                source_text,
                SourceCodeType::Script { strict: true },
                #[cfg(feature = "typescript")]
                false,
                gc.nogc(),
            )
        }
        .unwrap();
        let cap = agent.heap.source_codes.capacity();
        // Force the vector capacity to double, reallocating the vector.
        agent
            .heap
            .source_codes
            .reserve(cap - agent.heap.source_codes.len() + 1);
        assert_ne!(agent.heap.source_codes.capacity(), cap);
        // Check something regarding the program contents. If reallocating the
        // SourceCodes vector invalidates the Program's references into the
        // allocator, this should catch that under Miri.
        assert!(body[0].is_declaration());
    }

    #[cfg(feature = "typescript")]
    fn parse_typescript_module(source: &'static str) -> Result<(), std::string::String> {
        let (mut gc, mut scope) = unsafe { GcScope::create_root() };
        let mut gc = GcScope::new(&mut gc, &mut scope);
        let mut agent = Agent::new(AgentOptions::default(), &DefaultHostHooks);
        initialize_default_realm(&mut agent, gc.reborrow());
        let source_text = String::from_static_str(&mut agent, source, gc.nogc());
        // SAFETY: tests.
        unsafe {
            SourceCode::parse_source(
                &mut agent,
                source_text,
                SourceCodeType::Module,
                true,
                gc.nogc(),
            )
        }
        .map(|_| ())
        .map_err(|errors| errors[0].message.to_string())
    }

    #[cfg(feature = "typescript")]
    #[test]
    fn erasable_typescript_parses() {
        parse_typescript_module(
            "function f(x: number): number;\nfunction f(x: any) { return x; }\n\
             class C { constructor(); constructor(a?: number) {} declare d: number; [k: string]: any; }\n\
             namespace Types { export type T = string; }\n\
             declare namespace Ambient { const x: number; }",
        )
        .unwrap();
    }

    #[cfg(feature = "typescript")]
    #[test]
    fn non_erasable_typescript_is_rejected() {
        for source in [
            "class C { constructor(private a: number) {} }",
            "namespace N { export const x = 1; }",
            "import fs = require('fs');",
            "export = 1;",
        ] {
            assert!(parse_typescript_module(source).is_err(), "{source}");
        }
    }
}
