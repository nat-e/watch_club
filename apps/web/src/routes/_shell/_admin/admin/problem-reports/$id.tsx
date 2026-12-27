import {useMutation} from '@tanstack/react-query';
import {createFileRoute} from '@tanstack/react-router';
import {
  archiveProblemReportMutation,
  useProblemReports,
} from '@watchclub/core/problem-reports/problem-reports';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {BackToReports, ProblemReportView} from '@/components/problem-reports/problem-reports';

/** A Problem Report that the Instance Administrator picked in the list. */
export const Route = createFileRoute('/_shell/_admin/admin/problem-reports/$id')({
  component: OpenProblemReport,
});

function OpenProblemReport() {
  const {id} = Route.useParams();
  // Afresh for each report, with its own archiving
  return <ProblemReportById key={id} id={id} />;
}

function ProblemReportById({id}: {id: string}) {
  const {t} = useTranslation(['web', 'core']);
  const {archived: isArchived} = Route.useSearch();
  const navigate = Route.useNavigate();
  const {reports} = useProblemReports(isArchived);
  const archive = useMutation(archiveProblemReportMutation);
  const report = reports.find(each => each.id === id);

  if (!report) {
    // Archiving it takes it out of the list just before the list replaces it
    return archive.isIdle ? (
      <div className="flex flex-col gap-group px-page py-page-y">
        <BackToReports isArchived={isArchived} />
        <p role="alert" className="text-muted-foreground">
          {t($ => $.web.problemReports.notFound)}
        </p>
      </div>
    ) : null;
  }

  return (
    <ProblemReportView
      report={report}
      isArchiving={archive.isPending}
      onArchive={() => {
        archive.mutate(id, {
          onSuccess: () => {
            toast.success(t($ => $.web.problemReports.reportArchived));
            void navigate({to: '/admin/problem-reports'});
          },
          onError: () => {
            toast.error(t($ => $.core.errors.somethingWentWrong));
          },
        });
      }}
    />
  );
}
