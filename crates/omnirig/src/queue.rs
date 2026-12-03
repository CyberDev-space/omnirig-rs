// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, CmdQue.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The queue of commands that wait to be sent to the rig.

use std::collections::VecDeque;

use crate::params::RigParam;

/// `CmdQue.pas, TCommandKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandKind {
    Init,
    Write,
    Status,
    Custom,
}

/// `CmdQue.pas, TExchangePhase`. A new queue is in the first phase, as a
/// zero-filled Pascal object is; starting the rig makes it idle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExchangePhase {
    #[default]
    Sending,
    Receiving,
    Idle,
}

/// `CmdQue.pas, TQueueItem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueItem {
    pub code: Vec<u8>,
    pub kind: CommandKind,
    /// the parameter of a write command
    pub param: RigParam,
    /// the ordinal number of an init or status command
    pub number: usize,
    /// who sent a custom command
    pub cust_sender: usize,
    pub reply_length: i32,
    pub reply_end: Vec<u8>,
}

impl QueueItem {
    pub fn new(kind: CommandKind, code: Vec<u8>, reply_length: i32, reply_end: Vec<u8>) -> QueueItem {
        QueueItem { code, kind, param: RigParam::None, number: 0, cust_sender: 0, reply_length, reply_end }
    }

    /// `CmdQue.pas, TQueueItem.NeedsReply`.
    pub fn needs_reply(&self) -> bool {
        self.reply_length > 0 || !self.reply_end.is_empty()
    }
}

/// `CmdQue.pas, TCommandQueue`. The first item is the one being worked on.
#[derive(Clone, Debug, Default)]
pub struct CommandQueue {
    items: VecDeque<QueueItem>,
    pub phase: ExchangePhase,
}

impl CommandQueue {
    /// `TCommandQueue.Add`.
    pub fn add(&mut self, item: QueueItem) {
        self.items.push_back(item);
    }

    /// `TCommandQueue.AddBeforeStatusCommands`: after the item being worked
    /// on, before the first status command.
    pub fn add_before_status_commands(&mut self, item: QueueItem) {
        let index =
            self.items.iter().skip(1).position(|i| i.kind == CommandKind::Status).map_or(self.items.len(), |i| i + 1);
        self.items.insert(index, item);
    }

    /// `TCommandQueue.HasStatusCommands`.
    pub fn has_status_commands(&self) -> bool {
        self.items.iter().any(|i| i.kind == CommandKind::Status)
    }

    /// `TCommandQueue.CurrentCmd`.
    pub fn current_cmd(&self) -> Option<&QueueItem> {
        self.items.front()
    }

    /// `FQueue.Delete(0)`.
    pub fn delete_current(&mut self) {
        self.items.pop_front();
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &QueueItem> {
        self.items.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: CommandKind, code: &[u8]) -> QueueItem {
        QueueItem::new(kind, code.to_vec(), 0, Vec::new())
    }

    fn codes(queue: &CommandQueue) -> Vec<&[u8]> {
        queue.iter().map(|i| i.code.as_slice()).collect()
    }

    #[test]
    fn a_reply_is_needed_when_a_length_or_an_end_is_given() {
        assert!(!item(CommandKind::Write, b"a").needs_reply());
        assert!(QueueItem::new(CommandKind::Write, vec![1], 5, vec![]).needs_reply());
        assert!(QueueItem::new(CommandKind::Write, vec![1], 0, vec![b';']).needs_reply());
    }

    #[test]
    fn write_commands_go_before_status_commands() {
        let mut queue = CommandQueue::default();
        queue.add(item(CommandKind::Init, b"i1"));
        queue.add(item(CommandKind::Status, b"s1"));
        queue.add(item(CommandKind::Status, b"s2"));
        queue.add_before_status_commands(item(CommandKind::Write, b"w1"));
        queue.add_before_status_commands(item(CommandKind::Write, b"w2"));
        assert_eq!(codes(&queue), [b"i1", b"w1", b"w2", b"s1", b"s2"]);
    }

    #[test]
    fn the_command_being_worked_on_keeps_its_place() {
        let mut queue = CommandQueue::default();
        queue.add(item(CommandKind::Status, b"s1"));
        queue.add(item(CommandKind::Status, b"s2"));
        queue.add_before_status_commands(item(CommandKind::Write, b"w1"));
        assert_eq!(codes(&queue), [b"s1", b"w1", b"s2"]);

        let mut queue = CommandQueue::default();
        queue.add_before_status_commands(item(CommandKind::Write, b"w1"));
        queue.add(item(CommandKind::Status, b"s1"));
        queue.delete_current();
        queue.add_before_status_commands(item(CommandKind::Write, b"w2"));
        assert_eq!(codes(&queue), [b"s1", b"w2"]);
        assert!(queue.has_status_commands());
    }
}
