//! Data of one JavaScript environment: the main thread or a worker.

use std::cell::OnceCell;
use std::rc::Rc;

use crate::cache::TextCache;
use crate::helpers::Helpers;
use crate::napi::{Env, Reference, Registry};
use crate::re2::Re2;
use crate::set::Re2Set;

/// Every function of the addon gets a pointer to this.
pub struct EnvData {
    pub constructor: OnceCell<Reference>,
    pub set_constructor: OnceCell<Reference>,
    pub re2_objects: Rc<Registry<Re2>>,
    pub set_objects: Rc<Registry<Re2Set>>,
    pub helpers: Helpers,
    pub cache: Rc<TextCache>,
}

impl EnvData {
    /// Releases what the environment holds. Runs once, when it ends.
    pub fn release(&self, env: Env<'_>) {
        self.cache.clear(env);
        self.helpers.release(env);
        for constructor in [&self.constructor, &self.set_constructor] {
            if let Some(&reference) = constructor.get() {
                env.release(reference);
            }
        }
    }
}
