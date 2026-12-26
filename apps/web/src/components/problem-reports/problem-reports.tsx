import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import {Link, useNavigate} from '@tanstack/react-router';
import type {ProblemReport} from '@watchclub/api';
import {useProblemReportDetails} from '@watchclub/core/problem-reports/problem-reports';
import {cn} from 'cn';
import {ArchiveIcon, ArrowLeftIcon, FlagIcon, PlayIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {VideoPicture} from '@/components/playback-sessions/tv-controls';
import {PROBLEM_CATEGORY_ICONS} from '@/components/problem-reports/problem-category-icons';
import {Button, buttonVariants} from '@/components/ui/button';
import {Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle} from '@/components/ui/empty';
import {SidebarTrigger} from '@/components/ui/sidebar';
import {toggleVariants} from '@/components/ui/toggle';

/** The bar of the Problem reports page, as `Page` draws it, with the switch. */
export function ProblemReportsBar({
  isArchived,
  className,
}: {
  isArchived: boolean;
  className?: string;
}) {
  const {t} = useTranslation('web');
  return (
    <header
      className={cn(
        'sticky top-0 z-10 flex h-16 shrink-0 items-center gap-2 border-b bg-background px-page',
        className,
      )}
    >
      <SidebarTrigger className="md:hidden" />
      <h1 className="truncate text-base font-semibold max-md:mr-auto md:flex-1">
        {t($ => $.web.problemReports.title)}
      </h1>
      <OpenOrArchivedSwitch isArchived={isArchived} />
    </header>
  );
}

/** The switch between the open and the archived reports, which leaves the report that's open. */
export function OpenOrArchivedSwitch({isArchived}: {isArchived: boolean}) {
  const {t} = useTranslation('web');
  const navigate = useNavigate();
  const pillClasses = cn(toggleVariants({variant: 'pill', size: 'sm'}));

  return (
    <RadioGroup
      aria-label={t($ => $.web.problemReports.shown)}
      value={isArchived ? 'archived' : 'open'}
      onValueChange={shown => {
        void navigate({to: '/admin/problem-reports', search: {archived: shown === 'archived'}});
      }}
      className="flex shrink-0 gap-tight"
    >
      <Radio.Root value="open" className={pillClasses}>
        {t($ => $.web.problemReports.open)}
      </Radio.Root>
      <Radio.Root value="archived" className={pillClasses}>
        {t($ => $.web.problemReports.archived)}
      </Radio.Root>
    </RadioGroup>
  );
}

/** The page without any report to list: what it's for, or that none is archived. */
export function NoProblemReports({isArchived}: {isArchived: boolean}) {
  const {t} = useTranslation('web');
  return (
    <Empty>
      <EmptyHeader>
        <EmptyMedia variant="icon">{isArchived ? <ArchiveIcon /> : <FlagIcon />}</EmptyMedia>
        <EmptyTitle>
          {isArchived
            ? t($ => $.web.problemReports.noArchivedReports)
            : t($ => $.web.problemReports.noOpenReports)}
        </EmptyTitle>
        {!isArchived && (
          <EmptyDescription>{t($ => $.web.problemReports.emptyDescription)}</EmptyDescription>
        )}
      </EmptyHeader>
    </Empty>
  );
}

/** The Problem Reports, the newest first, with the open one selected. */
export function ProblemReportList({
  reports,
  isArchived,
  openId,
}: {
  reports: ProblemReport[];
  isArchived: boolean;
  /** The ID of the report beside the list, if any */
  openId?: string;
}) {
  return (
    <ul className="flex flex-col gap-px px-related py-group">
      {reports.map(report => (
        <li key={report.id}>
          <ProblemReportRow
            report={report}
            isArchived={isArchived}
            isSelected={report.id === openId}
          />
        </li>
      ))}
    </ul>
  );
}

/** A report in the list: the video and what's wrong, then when it was reported and by whom. */
function ProblemReportRow({
  report,
  isArchived,
  isSelected,
}: {
  report: ProblemReport;
  isArchived: boolean;
  isSelected: boolean;
}) {
  const {title, subtitle, image, reportedAt} = useProblemReportDetails(report);
  return (
    <Link
      to="/admin/problem-reports/$id"
      params={{id: report.id}}
      search={{archived: isArchived}}
      aria-current={isSelected ? 'true' : undefined}
      className="flex items-center gap-group rounded-control p-related transition-colors hover:bg-accent focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring aria-[current=true]:bg-selected"
    >
      <VideoPicture image={image} width={96} className="w-24 rounded-control" />
      <span className="flex min-w-0 flex-1 flex-col gap-tight text-sm">
        <span className="flex items-baseline gap-related">
          <span className="min-w-0 flex-1 truncate font-semibold">{title}</span>
          <span className="shrink-0 text-xs text-subtle-foreground">{reportedAt}</span>
        </span>
        {subtitle !== null && (
          <span className="truncate text-xs text-muted-foreground">{subtitle}</span>
        )}
        <span className="flex items-center gap-related text-muted-foreground">
          <Category report={report} className="flex-1" />
          <span className="flex min-w-0 max-w-1/2 items-center gap-tight text-xs">
            <UserAvatar user={report.reported_by} />
            <span className="truncate">{report.reported_by.username}</span>
          </span>
        </span>
      </span>
    </Link>
  );
}

/** What's wrong, as its icon and its name. */
function Category({report, className}: {report: ProblemReport; className?: string}) {
  const {categoryName} = useProblemReportDetails(report);
  const Icon = PROBLEM_CATEGORY_ICONS[report.category];
  return (
    <span className={cn('flex min-w-0 items-center gap-related', className)}>
      <Icon className="size-4 shrink-0 text-muted-foreground" />
      <span className="truncate">{categoryName}</span>
    </span>
  );
}

/**
 * An open report: the video, with Play at the time of the report and Archive, then what's wrong, and
 * what the Screen showed.
 */
export function ProblemReportView({
  report,
  isArchiving,
  onArchive,
}: {
  report: ProblemReport;
  isArchiving: boolean;
  onArchive: () => void;
}) {
  const {t} = useTranslation('web');
  const {title, subtitle, image, playAt, facts} = useProblemReportDetails(report);

  return (
    <section
      aria-label={title}
      className="flex min-h-0 flex-1 flex-col gap-cluster overflow-y-auto px-page py-page-y"
    >
      <BackToReports isArchived={report.archived_at !== null} />
      <header className="flex max-w-panel flex-wrap items-center gap-group">
        <VideoPicture image={image} width={160} className="w-40 rounded-control" />
        <div className="flex min-w-48 flex-1 flex-col gap-tight">
          <h2 className="font-heading text-xl font-semibold wrap-anywhere">{title}</h2>
          {subtitle !== null && <p className="text-muted-foreground">{subtitle}</p>}
        </div>
        <div className="flex flex-wrap gap-related">
          {playAt && (
            <Link
              to="/watch/$id"
              params={{id: playAt.mediaFileId}}
              search={{t: playAt.seconds}}
              className={buttonVariants({variant: 'secondary'})}
            >
              <PlayIcon />
              {playAt.label}
            </Link>
          )}
          {report.archived_at === null && (
            <Button variant="secondary" disabled={isArchiving} onClick={onArchive}>
              <ArchiveIcon />
              {t($ => $.web.problemReports.archive)}
            </Button>
          )}
        </div>
      </header>

      <div className="flex max-w-readable flex-col gap-tight">
        <Category report={report} className="font-semibold" />
        {report.comment !== null && (
          <p className="whitespace-pre-line text-muted-foreground wrap-anywhere">
            {report.comment}
          </p>
        )}
      </div>

      <dl className="grid max-w-panel grid-cols-[auto_1fr] items-baseline gap-x-group gap-y-related rounded-card border bg-card p-group text-sm">
        {facts.map(({label, value}) => (
          <div key={label} className="contents">
            <dt className="text-muted-foreground">{label}</dt>
            <dd className="min-w-0 wrap-anywhere">{value}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/** The link back to the list, where the list isn't beside the report. */
export function BackToReports({isArchived}: {isArchived: boolean}) {
  const {t} = useTranslation('web');
  const label = t($ => $.web.problemReports.backToReports);
  return (
    <Link
      to="/admin/problem-reports"
      search={{archived: isArchived}}
      aria-label={label}
      title={label}
      className={cn(
        buttonVariants({variant: 'ghost', size: 'icon'}),
        '-ml-related self-start rounded-full text-foreground pointer-coarse:size-touch-target @4xl/split-view:hidden',
      )}
    >
      <ArrowLeftIcon />
    </Link>
  );
}
