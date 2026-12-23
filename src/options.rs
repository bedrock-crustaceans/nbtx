#[cfg(any(binary, feature = "snbt", feature = "facet"))]
use bstr::BString;

#[cfg(any(binary, feature = "snbt", feature = "serde", feature = "facet"))]
use crate::error::max_depth_exceeded;
#[cfg(any(binary, feature = "snbt", feature = "serde", feature = "facet"))]
use crate::{Error, ErrorKind};

#[cfg(any(binary, feature = "snbt", feature = "facet"))]
pub(crate) const ENTRY_OVERHEAD: usize = size_of::<BString>() + 2 * size_of::<usize>();

/// Limits applied while decoding, keeping untrusted input from exhausting memory or stack.
///
/// All limits are finite by default. `max_bytes` limits how much input is read,
/// `max_memory` limits the memory the decoded value can take up, and `max_depth` limits
/// how deeply containers can be nested. The memory limit matters because a few bytes of
/// input can describe a much larger value, such as a list of a million empty compounds.
///
/// A compound with a repeated key fails with
/// [`ErrorKind::DuplicateKey`](crate::ErrorKind::DuplicateKey) unless
/// [`with_allow_duplicate_keys`](Self::with_allow_duplicate_keys) is set.
///
/// ```
/// let options = nbt::DecodeOptions::new().with_max_bytes(1 << 20).with_max_depth(32);
/// assert_eq!(options.max_bytes(), 1 << 20);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::struct_field_names)]
pub struct DecodeOptions {
    max_bytes: usize,
    max_memory: usize,
    max_depth: Option<usize>,
    allow_duplicate_keys: bool,
}

impl DecodeOptions {
    /// The default for [`max_bytes`](Self::max_bytes), 64 MiB.
    pub const DEFAULT_MAX_BYTES: usize = 64 << 20;
    /// The default for [`max_memory`](Self::max_memory), 128 MiB.
    pub const DEFAULT_MAX_MEMORY: usize = 128 << 20;
    /// The default for [`max_depth`](Self::max_depth), 512, matching Minecraft: Java
    /// Edition.
    ///
    /// Decoding and encoding work at any depth, but values decoded with a higher limit
    /// should be dropped with [`Value::drop_iterative`](crate::Value::drop_iterative). See
    /// [Deep values](crate::Value#deep-values).
    pub const DEFAULT_MAX_DEPTH: usize = 512;

    /// Creates options with the default limits.
    #[must_use]
    pub const fn new() -> Self {
        DecodeOptions {
            max_bytes: Self::DEFAULT_MAX_BYTES,
            max_memory: Self::DEFAULT_MAX_MEMORY,
            max_depth: None,
            allow_duplicate_keys: false,
        }
    }

    /// Sets the maximum number of input bytes, including the root header.
    #[must_use]
    pub const fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// Sets the maximum memory in bytes that the decoded value can take up.
    ///
    /// The count is estimated from the size of each element, string and array, and also
    /// includes the keys kept by typed decoding to detect repeated keys.
    #[must_use]
    pub const fn with_max_memory(mut self, max_memory: usize) -> Self {
        self.max_memory = max_memory;
        self
    }

    /// Sets the maximum nesting depth of containers.
    ///
    /// Without this, the limit is [`DEFAULT_MAX_DEPTH`](Self::DEFAULT_MAX_DEPTH), except in
    /// `nbt::serde`, which uses its lower `RECURSION_LIMIT` instead.
    #[must_use]
    pub const fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = Some(max_depth);
        self
    }

    /// Sets whether compounds can repeat a key, keeping the last value at the position of
    /// the first, as Minecraft does.
    ///
    /// This is off by default, and applies to both binary input and SNBT text, whatever
    /// they are decoded into. A compound containing both a field's name and its `alias`
    /// still fails with [`ErrorKind::DuplicateKey`](crate::ErrorKind::DuplicateKey).
    ///
    /// With this set, typed structs (and with `nbt::serde` also maps, enums and tuple
    /// structs) are decoded through a [`Compound`](crate::Compound) first, so their errors
    /// point at the start of the compound instead of the entry.
    ///
    /// ```
    /// # #[cfg(feature = "big-endian")]
    /// # {
    /// use nbt::{DecodeOptions, Encoding, ErrorKind, Value};
    ///
    /// let bytes = [10, 0, 0, 3, 0, 1, b'a', 0, 0, 0, 1, 3, 0, 1, b'a', 0, 0, 0, 2, 0];
    /// let err = nbt::from_slice::<Value>(&bytes, Encoding::BigEndian).unwrap_err();
    /// assert!(matches!(err.kind(), ErrorKind::DuplicateKey { .. }));
    /// assert_eq!(err.offset(), Some(12));
    ///
    /// let options = DecodeOptions::new().with_allow_duplicate_keys(true);
    /// let value: Value = nbt::from_slice_with(&bytes, Encoding::BigEndian, &options)?;
    /// assert_eq!(value.get("a"), Some(&Value::Int(2)));
    /// # }
    /// # Ok::<(), nbt::Error>(())
    /// ```
    #[must_use]
    pub const fn with_allow_duplicate_keys(mut self, allow: bool) -> Self {
        self.allow_duplicate_keys = allow;
        self
    }

    #[must_use]
    pub const fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// Returns the maximum memory in bytes that the decoded value can take up.
    #[must_use]
    pub const fn max_memory(&self) -> usize {
        self.max_memory
    }

    /// Returns the maximum nesting depth of containers, or `None` if it was not set and each
    /// function uses its own default.
    #[must_use]
    pub const fn max_depth(&self) -> Option<usize> {
        self.max_depth
    }

    #[cfg(any(binary, feature = "snbt", feature = "facet"))]
    pub(crate) const fn max_depth_or_default(&self) -> usize {
        self.max_depth_or(Self::DEFAULT_MAX_DEPTH)
    }

    #[cfg(any(binary, feature = "snbt", feature = "facet", feature = "serde"))]
    pub(crate) const fn max_depth_or(&self, default: usize) -> usize {
        match self.max_depth {
            Some(max_depth) => max_depth,
            None => default,
        }
    }

    /// Returns `true` if compounds can repeat a key, with the last value winning.
    #[must_use]
    pub const fn allow_duplicate_keys(&self) -> bool {
        self.allow_duplicate_keys
    }
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// Limits applied while encoding.
///
/// `max_depth` limits how deeply containers can be nested, and must be raised along
/// with [`DecodeOptions::max_depth`] to encode values decoded with a higher limit.
///
/// ```
/// let options = nbt::EncodeOptions::new().with_max_depth(1024);
/// assert_eq!(options.max_depth(), Some(1024));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EncodeOptions {
    max_depth: Option<usize>,
}

impl EncodeOptions {
    /// The default for [`max_depth`](Self::max_depth), the same as
    /// [`DecodeOptions::DEFAULT_MAX_DEPTH`].
    pub const DEFAULT_MAX_DEPTH: usize = DecodeOptions::DEFAULT_MAX_DEPTH;

    /// Creates options with the default limits.
    #[must_use]
    pub const fn new() -> Self {
        EncodeOptions { max_depth: None }
    }

    /// Sets the maximum nesting depth of containers.
    ///
    /// Without this, the limit is [`DEFAULT_MAX_DEPTH`](Self::DEFAULT_MAX_DEPTH), except in
    /// `nbt::serde`, which uses its lower `RECURSION_LIMIT` instead.
    #[must_use]
    pub const fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = Some(max_depth);
        self
    }

    /// Returns the maximum nesting depth of containers, or `None` if it was not set and each
    /// function uses its own default.
    #[must_use]
    pub const fn max_depth(&self) -> Option<usize> {
        self.max_depth
    }

    #[cfg(any(binary, feature = "facet"))]
    pub(crate) const fn max_depth_or_default(&self) -> usize {
        self.max_depth_or(Self::DEFAULT_MAX_DEPTH)
    }

    #[cfg(any(binary, feature = "facet", feature = "serde"))]
    pub(crate) const fn max_depth_or(&self, default: usize) -> usize {
        match self.max_depth {
            Some(max_depth) => max_depth,
            None => default,
        }
    }
}

impl Default for EncodeOptions {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(any(binary, feature = "snbt", feature = "serde", feature = "facet"))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Depth {
    level: usize,
    max: usize,
}

#[cfg(any(binary, feature = "snbt", feature = "serde", feature = "facet"))]
impl Depth {
    pub(crate) fn new(max: usize) -> Self {
        Depth { level: 0, max }
    }

    #[inline]
    pub(crate) fn check(self) -> Result<(), Error> {
        if self.level >= self.max {
            return Err(max_depth_exceeded(self.max));
        }
        Ok(())
    }

    #[inline]
    pub(crate) fn nested(self, levels: usize) -> Self {
        Depth {
            level: self.level + levels,
            ..self
        }
    }

    #[cfg(any(binary, feature = "snbt"))]
    #[inline]
    pub(crate) fn enter(self, levels: usize) -> Result<(), Error> {
        self.nested(levels).check()
    }
}

#[cfg(any(binary, feature = "snbt", feature = "serde", feature = "facet"))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Budget {
    max_memory: usize,
    memory_left: usize,
    #[cfg(any(binary, feature = "snbt"))]
    allow_duplicate_keys: bool,
}

#[cfg(any(binary, feature = "snbt", feature = "serde", feature = "facet"))]
impl Budget {
    #[cfg(any(binary, feature = "snbt", feature = "facet"))]
    pub(crate) fn new(options: &DecodeOptions) -> Self {
        Budget {
            max_memory: options.max_memory,
            memory_left: options.max_memory,
            #[cfg(any(binary, feature = "snbt"))]
            allow_duplicate_keys: options.allow_duplicate_keys,
        }
    }

    #[cfg(feature = "serde")]
    pub(crate) fn unlimited() -> Self {
        Budget {
            max_memory: usize::MAX,
            memory_left: usize::MAX,
            #[cfg(any(binary, feature = "snbt"))]
            allow_duplicate_keys: false,
        }
    }

    #[cfg(any(binary, feature = "snbt"))]
    pub(crate) fn allows_duplicate_keys(&self) -> bool {
        self.allow_duplicate_keys
    }

    #[inline]
    pub(crate) fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        match self.memory_left.checked_sub(bytes) {
            Some(left) => {
                self.memory_left = left;
                Ok(())
            }
            None => Err(Error::new(ErrorKind::MaxMemoryExceeded {
                max: self.max_memory,
            })),
        }
    }
}
