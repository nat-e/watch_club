import {createFileRoute, notFound} from '@tanstack/react-router';
import {requireSignIn} from '@/lib/require-sign-in';

/**
 * The developer tools, such as prototypes, which only the dev server shows: in a production build,
 * they're not found. Any signed-in User can open them, and each page draws its own frame.
 *
 * The pages below set their components and loader only while `import.meta.env.DEV` is true, so that
 * a production build drops their code and the tools they import. Their routes stay, so the route
 * tree is the same in both.
 */
export const Route = createFileRoute('/_dev')({
  beforeLoad: async ({context, location}) => {
    if (!import.meta.env.DEV) {
      throw notFound();
    }
    await requireSignIn(context.queryClient, location);
  },
});
