#![cfg(all(feature = "server", not(feature = "local")))]
//! Sketch: check dependencies and conflicts between packages at compile time,
//! on top of the public builder. `register` and `build` stay as they are.
use std::marker::PhantomData;

use rmcp::{
    RoleServer, ServerHandler,
    extension::{Extension, RegistrationError, Server, Wrapped},
    model::JsonObject,
};

/// What a package states about itself before any code runs.
trait Package {
    const ID: &'static str;
    const REQUIRES: &'static [&'static str] = &[];
    const METHODS: &'static [&'static str] = &[];
    fn extension(self) -> Result<Extension<RoleServer>, RegistrationError>;
}

struct Node {
    id: &'static str,
    requires: &'static [&'static str],
    methods: &'static [&'static str],
    next: Option<&'static Node>,
}

trait Installed {
    const HEAD: Option<&'static Node>;
}
struct Nothing;
impl Installed for Nothing {
    const HEAD: Option<&'static Node> = None;
}
struct With<P, L>(PhantomData<fn() -> (P, L)>);
impl<P: Package, L: Installed> With<P, L> {
    const NODE: &'static Node = &Node {
        id: P::ID,
        requires: P::REQUIRES,
        methods: P::METHODS,
        next: L::HEAD,
    };
}
impl<P: Package, L: Installed> Installed for With<P, L> {
    const HEAD: Option<&'static Node> = Some(Self::NODE);
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn has_id(mut list: Option<&'static Node>, id: &str) -> bool {
    while let Some(node) = list {
        if same(node.id, id) {
            return true;
        }
        list = node.next;
    }
    false
}

const fn has_method(mut list: Option<&'static Node>, method: &str) -> bool {
    while let Some(node) = list {
        let mut i = 0;
        while i < node.methods.len() {
            if same(node.methods[i], method) {
                return true;
            }
            i += 1;
        }
        list = node.next;
    }
    false
}

/// Runs in the compiler. The order of packages does not matter.
const fn check(all: Option<&'static Node>) {
    let mut list = all;
    while let Some(node) = list {
        assert!(!has_id(node.next, node.id), "extension registered twice");
        let mut i = 0;
        while i < node.requires.len() {
            assert!(
                has_id(all, node.requires[i]),
                "required extension is missing"
            );
            i += 1;
        }
        let mut i = 0;
        while i < node.methods.len() {
            assert!(
                !has_method(node.next, node.methods[i]),
                "two extensions declare the same method"
            );
            i += 1;
        }
        list = node.next;
    }
}

struct StaticServer<S, L> {
    server: Server<S>,
    installed: PhantomData<fn() -> L>,
}

impl<S: ServerHandler> StaticServer<S, Nothing> {
    fn new(handler: S) -> Self {
        Self {
            server: Server::new(handler),
            installed: PhantomData,
        }
    }
}

impl<S: ServerHandler, L: Installed> StaticServer<S, L> {
    fn with<P: Package>(
        mut self,
        package: P,
    ) -> Result<StaticServer<S, With<P, L>>, RegistrationError> {
        self.server.register(package.extension()?)?;
        Ok(StaticServer {
            server: self.server,
            installed: PhantomData,
        })
    }

    fn build(self) -> Result<Wrapped<RoleServer, S>, RegistrationError> {
        const { check(L::HEAD) };
        self.server.build()
    }
}

struct Handler;
impl ServerHandler for Handler {}

struct Files;
impl Package for Files {
    const ID: &'static str = "test/files";
    const METHODS: &'static [&'static str] = &["test/files/open"];
    fn extension(self) -> Result<Extension<RoleServer>, RegistrationError> {
        Ok(Extension::new(Self::ID, JsonObject::new()))
    }
}

struct Search;
impl Package for Search {
    const ID: &'static str = "test/search";
    const REQUIRES: &'static [&'static str] = &["test/files"];
    fn extension(self) -> Result<Extension<RoleServer>, RegistrationError> {
        Ok(Extension::new(Self::ID, JsonObject::new()))
    }
}

#[test]
fn a_complete_set_builds_in_any_order() -> Result<(), RegistrationError> {
    StaticServer::new(Handler)
        .with(Files)?
        .with(Search)?
        .build()?;
    StaticServer::new(Handler)
        .with(Search)?
        .with(Files)?
        .build()?;
    Ok(())
}
