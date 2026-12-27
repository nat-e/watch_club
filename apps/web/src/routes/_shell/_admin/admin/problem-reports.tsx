import {
  createFileRoute,
  Outlet,
  type SearchSchemaInput,
  stripSearchParams,
  useParams,
} from '@tanstack/react-router';
import {
  problemReportsQuery,
  useProblemReports,
} from '@watchclub/core/problem-reports/problem-reports';
import {cn} from 'cn';
import {useTranslation} from 'react-i18next';
import {Page, PageBar} from '@/components/layouts/page';
import {SplitView} from '@/components/layouts/split-view';
import {
  NoProblemReports,
  OpenOrArchivedSwitch,
  ProblemReportList,
} from '@/components/problem-reports/problem-reports';
import {SomethingWentWrong} from '@/components/something-went-wrong';
import {Button} from '@/components/ui/button';

/** The reports that the page shows, in its address: the open ones, or the archived ones. */
interface ProblemReportsSearch {
  archived: boolean;
}

/**
 * Problem reports, where the Instance Administrator reads what Users reported from the Player and
 * the Remote: the list, the newest first, beside the open report, and a switch to the archived ones.
 * Narrower pages show the list, or the open report in its place.
 */
export const Route = createFileRoute('/_shell/_admin/admin/problem-reports')({
  // Links may leave it out
  validateSearch: (
    search: Partial<ProblemReportsSearch> & SearchSchemaInput,
    // From an address, it's a text
  ): ProblemReportsSearch => ({archived: String(search.archived) === 'true'}),
  search: {middlewares: [stripSearchParams({archived: false})]},
  loaderDeps: ({search}) => ({archived: search.archived}),
  loader: ({context, deps}) =>
    context.queryClient.prefetchQuery(problemReportsQuery(deps.archived)),
  component: ProblemReports,
});

function ProblemReports() {
  const {t} = useTranslation(['web', 'core']);
  const {archived: isArchived} = Route.useSearch();
  const {status, reports, retry} = useProblemReports(isArchived);
  // The open report's
  const {id: openId} = useParams({strict: false});
  const isOpen = openId !== undefined;

  if (status === 'done' && (reports.length > 0 || isOpen)) {
    return (
      <SplitView
        bar={
          <PageBar
            title={t($ => $.web.problemReports.title)}
            actions={<OpenOrArchivedSwitch isArchived={isArchived} />}
            className={cn(isOpen && 'max-md:hidden')}
          />
        }
        list={<ProblemReportList reports={reports} isArchived={isArchived} openId={openId} />}
        listLabel={t($ => $.web.problemReports.title)}
        isOpen={isOpen}
        detail={<Outlet />}
      />
    );
  }

  return (
    <Page
      title={t($ => $.web.problemReports.title)}
      actions={<OpenOrArchivedSwitch isArchived={isArchived} />}
    >
      {status === 'failed' && (
        <div className="flex flex-col items-start gap-2">
          <SomethingWentWrong />
          <Button variant="secondary" onClick={retry}>
            {t($ => $.core.controls.tryAgain)}
          </Button>
        </div>
      )}
      {status === 'done' && <NoProblemReports isArchived={isArchived} />}
    </Page>
  );
}
