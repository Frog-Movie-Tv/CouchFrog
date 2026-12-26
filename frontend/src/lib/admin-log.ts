import type { AdminLogLine } from './types';

/*
 * What a line of Administration's log says. The server keeps a word for
 * each thing done; the sentence is made here: who, what, and to whom.
 */

/** A role as the sentence needs it. */
const BECAME: Record<string, string> = {
	owner: 'an owner',
	admin: 'an administrator',
	moderator: 'a moderator',
	user: 'a member'
};

export interface LogSentence {
	/** Whoever did it. */
	by: string;
	/** The words between the two names. */
	did: string;
	/** Whom it was done to, when it was someone who is still here. */
	about: string | null;
	/** What follows the second name. */
	after: string;
	/** The words that were written: a warning, an announcement. */
	quote: string | null;
}

export function logSentence(line: AdminLogLine): LogSentence {
	const detail = line.detail ?? '';
	const say = (did: string, after = '', quote: string | null = null): LogSentence => ({
		by: line.by ?? 'A deleted account',
		did,
		about: line.about,
		after,
		quote
	});
	/** For what is always done to someone, also once they are gone. */
	const to = (did: string, after = '', quote: string | null = null): LogSentence =>
		say(line.about ? did : `${did} a deleted account`, after, quote);

	switch (line.action) {
		case 'role':
			return to('made', BECAME[detail] ?? detail);
		case 'switched_off':
			return to('switched off');
		case 'switched_on':
			return to('switched on');
		case 'profile_cleared':
			return to('cleared the profile of');
		case 'email_set':
			return to('changed the email of');
		case 'reset_sent':
			return to('sent a password reset to');
		case 'deleted':
			return say(`deleted ${detail || 'an account'}`);
		case 'warned':
			return to('warned', '', detail || null);
		case 'report_handled':
			return to('closed a report about');
		case 'report_opened':
			return to('opened a report again about');
		case 'announced':
			return say('put up an announcement', '', detail || null);
		case 'announcement_removed':
			return say('took the announcement down');
		case 'sign_ups_blocked':
			return say(`blocked sign-ups from ${detail}`);
		case 'sign_ups_allowed':
			return say(`allowed sign-ups from ${detail}`);
		case 'badge_made':
			return say(`made the badge ${detail}`);
		case 'badge_changed':
			return say(`changed the badge ${detail}`);
		case 'badge_deleted':
			return say(`deleted the badge ${detail}`);
		case 'badge_given':
			return to(`gave ${detail} to`);
		case 'badge_taken':
			return to(`took ${detail} from`);
		case 'event_on':
			return say(`switched on the event ${detail}`);
		case 'event_off':
			return say(`switched off the event ${detail}`);
		case 'event_pinned':
			return say(`changed the time of the event ${detail}`);
		case 'event_removed':
			return say(`removed the event ${detail}`);
		case 'event_restored':
			return say(`put back the event ${detail}`);
	}
	return say(line.action.replaceAll('_', ' '));
}
