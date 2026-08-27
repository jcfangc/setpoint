#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ResourceKey {
    pub type_name: &'static str,
    pub name: String,
}

mod impls_for_resource_key;
