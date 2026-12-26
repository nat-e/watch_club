import {createFileRoute} from '@tanstack/react-router';
import {useProblemReports} from '@watchclub/core/problem-reports/problem-reports';
import {OpenFirstItem} from '@/components/layouts/split-view';

/**
 * Problem reports while the Instance Administrator hasn't picked one: the newest opens where the list
 * shows beside it; elsewhere the list shows alone.
 */
export const Route = createFileRoute('/_shell/_admin/admin/problem-reports/')({
  component: OpenNewestReport,
});

function OpenNewestReport() {
  const {archived: isArchived} = Route.useSearch();
  const {reports} = useProblemReports(isArchived);
  return (
    <OpenFirstItem
      itemRoute="/admin/problem-reports/$id"
      firstItemId={reports[0]?.id}
      search={{archived: isArchived}}
    />
  );
}
