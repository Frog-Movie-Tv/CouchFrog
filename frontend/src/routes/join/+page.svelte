<script lang="ts">
	// Invite links are gone: anyone can sign up. An old link lands there.
	import { goto } from '$app/navigation';

	$effect(() => {
		void goto('/signup', { replaceState: true });
	});
</script>
