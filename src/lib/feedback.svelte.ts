// Feedback to Wren's maker: the form's state (kept until it is sent, so a
// failed send can be retried) and the rules the receiver applies to files.
// Sending happens in Rust (src-tauri/src/feedback.rs).
import { invoke } from '@tauri-apps/api/core';
import type { Attachment } from './types';

export * from './feedbackRules';
import type { Diagnostics, FeedbackKind } from './feedbackRules';

export const feedback = $state({ open: false });

export const draft = $state({
  kind: 'bug' as FeedbackKind,
  rating: null as number | null,
  message: '',
  email: '',
  includeDiagnostics: true,
  files: [] as Attachment[],
});

export function openFeedback() {
  feedback.open = true;
}

export function clearDraft() {
  draft.kind = 'bug';
  draft.rating = null;
  draft.message = '';
  draft.email = '';
  draft.includeDiagnostics = true;
  draft.files = [];
}

/** Rust keeps the answer for 5 minutes, so this is quick after the first time. */
export function loadDiagnostics(): Promise<Diagnostics> {
  return invoke<Diagnostics>('feedback_info');
}

/** Sends the draft; returns the receiver's id. */
export async function sendDraft(): Promise<string> {
  return invoke<string>('send_feedback', {
    report: {
      kind: draft.kind,
      rating: draft.rating,
      message: draft.message,
      email: draft.email.trim() || null,
      includeDiagnostics: draft.includeDiagnostics,
      files: draft.files.map((f) => f.path),
      fromPhone: null,
    },
  });
}
