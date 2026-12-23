use super::{Input, Num, Reader, Wire};
use crate::error::unexpected_end;
use crate::options::{Budget, Depth};
use crate::split::{LeafTag, TagKind};
use crate::{Error, Tag};

impl<I: Input> Reader<I> {
    pub(crate) fn budget(&mut self) -> &mut Budget {
        &mut self.budget
    }

    pub(crate) fn depth(&self) -> Depth {
        self.depth
    }

    fn skip_str<W: Wire>(&mut self) -> Result<(), Error> {
        let len = self.read_str_len::<W>()?;
        self.input.skip(len)
    }

    fn skip_nums<W: Wire, T: Num>(&mut self, len: usize) -> Result<(), Error> {
        T::skip_many::<W, I>(self, len)
    }

    pub(crate) fn skip_payload<W: Wire>(&mut self, tag: Tag, depth: usize) -> Result<(), Error> {
        let mut stack = std::mem::take(&mut self.skipping);
        let skipped = self.skip_with::<W>(&mut stack, tag, depth);
        stack.clear();
        self.skipping = stack;
        skipped
    }

    fn skip_with<W: Wire>(
        &mut self,
        stack: &mut Vec<Skipping>,
        mut tag: Tag,
        depth: usize,
    ) -> Result<(), Error> {
        loop {
            match tag.kind() {
                TagKind::End => return Err(unexpected_end()),
                TagKind::Leaf(leaf) => self.skip_leaf::<W>(leaf)?,
                TagKind::Compound => {
                    self.enter(depth + stack.len())?;
                    stack.push(Skipping::Compound);
                }
                TagKind::List => {
                    self.enter(depth + stack.len())?;
                    let elem = self.read_tag()?;
                    let len = self.read_len::<W>(elem)?;
                    if let Some(left) = self.skip_leaf_list::<W>(elem, len)? {
                        stack.push(Skipping::List { elem, left });
                    }
                }
            }
            tag = loop {
                match stack.last_mut() {
                    None => return Ok(()),
                    Some(Skipping::Compound) => {
                        let tag = self.read_tag()?;
                        if tag == Tag::End {
                            stack.pop();
                            continue;
                        }
                        self.skip_str::<W>()?;
                        break tag;
                    }
                    Some(Skipping::List { elem, left }) => {
                        if *left == 0 {
                            stack.pop();
                            continue;
                        }
                        *left -= 1;
                        break *elem;
                    }
                }
            };
        }
    }

    fn skip_leaf_list<W: Wire>(&mut self, elem: Tag, len: usize) -> Result<Option<usize>, Error> {
        match elem {
            Tag::End if len != 0 => return Err(unexpected_end()),
            Tag::End => {}
            Tag::Byte => self.skip_nums::<W, i8>(len)?,
            Tag::Short => self.skip_nums::<W, i16>(len)?,
            Tag::Int => self.skip_nums::<W, i32>(len)?,
            Tag::Long => self.skip_nums::<W, i64>(len)?,
            Tag::Float => self.skip_nums::<W, f32>(len)?,
            Tag::Double => self.skip_nums::<W, f64>(len)?,
            _ => return Ok(Some(len)),
        }
        Ok(None)
    }

    fn skip_leaf<W: Wire>(&mut self, leaf: LeafTag) -> Result<(), Error> {
        match leaf {
            LeafTag::Byte => self.skip_nums::<W, i8>(1)?,
            LeafTag::Short => self.skip_nums::<W, i16>(1)?,
            LeafTag::Int => self.skip_nums::<W, i32>(1)?,
            LeafTag::Long => self.skip_nums::<W, i64>(1)?,
            LeafTag::Float => self.skip_nums::<W, f32>(1)?,
            LeafTag::Double => self.skip_nums::<W, f64>(1)?,
            LeafTag::String => self.skip_str::<W>()?,
            LeafTag::ByteArray => {
                let len = self.read_len::<W>(Tag::Byte)?;
                self.input.skip(len)?;
            }
            LeafTag::IntArray => {
                let len = self.read_len::<W>(Tag::Int)?;
                self.skip_nums::<W, i32>(len)?;
            }
            LeafTag::LongArray => {
                let len = self.read_len::<W>(Tag::Long)?;
                self.skip_nums::<W, i64>(len)?;
            }
        }
        Ok(())
    }
}

pub(crate) enum Skipping {
    Compound,
    List { elem: Tag, left: usize },
}
