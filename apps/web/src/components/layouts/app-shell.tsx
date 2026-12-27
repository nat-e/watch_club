import {useMutation, useQuery, useQueryClient, useSuspenseQuery} from '@tanstack/react-query';
import {Link, type LinkProps, useMatchRoute, useRouter} from '@tanstack/react-router';
import {type CurrentUser, logoutMutation} from '@watchclub/api';
import {currentUserQuery, forgetCurrentUser} from '@watchclub/core/accounts/current-user';
import {unreadCountQuery} from '@watchclub/core/conversations/conversations';
import {useInstanceName} from '@watchclub/core/instance';
import {sharedUnseenCountQuery} from '@watchclub/core/playlists/playlists';
import {unseenCountQuery} from '@watchclub/core/requests/requests';
import * as icons from 'lucide-react';
import {type ReactNode, useEffect} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {ScreenBar} from '@/components/playback-sessions/screen-bar';
import {Badge} from '@/components/ui/badge';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  useSidebar,
} from '@/components/ui/sidebar';

/**
 * The frame of the pages for signed-in Users: a sidebar with the navigation and their menu, beside
 * the page, over the Screen bar while they play something on another Screen. On phones, the sidebar
 * slides in from each page's bar. Its route must send visitors to sign in, with `requireSignIn`.
 */
export function AppShell({children}: {children: ReactNode}) {
  const {data: user} = useSuspenseQuery(currentUserQuery);
  const router = useRouter();
  const isSignedIn = user !== null;
  // Once nobody is signed in, however the session ended, running `beforeLoad` again sends the
  // visitor to sign in
  useEffect(() => {
    if (!isSignedIn) {
      void router.invalidate();
    }
  }, [isSignedIn, router]);
  if (!user) {
    return null;
  }

  // `open` keeps the sidebar on wide screens, which have no button to bring it back
  return (
    <SidebarProvider open>
      <AppSidebar user={user} />
      <SidebarInset>
        {children}
        <ScreenBar />
      </SidebarInset>
    </SidebarProvider>
  );
}

/**
 * The navigation and the User's menu. On phones, it slides in over the page, and hides once one of
 * its links opens a page.
 */
function AppSidebar({user}: {user: CurrentUser}) {
  const {t} = useTranslation(['web', 'core']);
  const router = useRouter();
  const {setOpenMobile} = useSidebar();
  const instanceName = useInstanceName();
  const {data: unseen} = useQuery(unseenCountQuery);
  const {data: unread} = useQuery(unreadCountQuery);
  const {data: sharedUnseen} = useQuery(sharedUnseenCountQuery);
  useEffect(
    () =>
      router.subscribe('onResolved', () => {
        setOpenMobile(false);
      }),
    [router, setOpenMobile],
  );

  return (
    // No border: the sidebar's color sets it apart from the page
    <Sidebar className="group-data-[side=left]:border-r-0">
      <SidebarHeader>
        <SidebarMenu>
          <SidebarMenuItem>
            <SidebarMenuButton size="lg" render={<Link to="/" />}>
              <span className="font-heading text-base font-semibold">{instanceName}</span>
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarHeader>
      <SidebarContent>
        <SidebarGroup>
          <SidebarGroupContent>
            <nav aria-label={t($ => $.web.shell.navigation)}>
              <SidebarMenu className="gap-px">
                <SectionLink to="/" icon={icons.HouseIcon} label={t($ => $.core.home.title)} />
                <SectionLink
                  to="/browse"
                  alsoActiveOn={['/search']}
                  icon={icons.ClapperboardIcon}
                  label={t($ => $.core.browse.title)}
                />
                <SectionLink
                  to="/playlists"
                  icon={icons.ListIcon}
                  label={t($ => $.core.playlists.title)}
                  count={sharedUnseen?.count}
                  countLabel={t($ => $.core.playlists.sharedUnseenCount, {
                    count: sharedUnseen?.count ?? 0,
                  })}
                />
                <SectionLink
                  to="/inbox"
                  icon={icons.InboxIcon}
                  label={t($ => $.core.inbox.title)}
                  count={unread?.count}
                  countLabel={t($ => $.core.inbox.unreadCount, {count: unread?.count ?? 0})}
                />
                <SectionLink
                  to="/my-requests"
                  icon={icons.DownloadIcon}
                  label={t($ => $.core.myRequests.navigationLabel)}
                  count={unseen?.count}
                  countLabel={t($ => $.core.myRequests.unseenCount, {count: unseen?.count ?? 0})}
                />
              </SidebarMenu>
            </nav>
          </SidebarGroupContent>
        </SidebarGroup>
      </SidebarContent>
      <SidebarFooter className="border-t border-sidebar-border">
        <SidebarMenu>
          <SidebarMenuItem>
            <UserMenu user={user} />
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarFooter>
    </Sidebar>
  );
}

/**
 * The link to one of the app's sections, highlighted on its page, the pages under it and those of
 * `alsoActiveOn`, with the number of new things there, which `countLabel` tells screen readers,
 * unless there are none.
 */
function SectionLink({
  to,
  alsoActiveOn = [],
  icon: Icon,
  label,
  count = 0,
  countLabel,
}: {
  to: LinkProps['to'];
  /** The routes outside its path that belong to the section, such as search for Browse */
  alsoActiveOn?: Array<LinkProps['to']>;
  icon: icons.LucideIcon;
  label: string;
  count?: number;
  countLabel?: string;
}) {
  const matchRoute = useMatchRoute();
  const isActive = [to, ...alsoActiveOn].some(
    // Every path starts with Home's, though no page is under Home
    route => matchRoute({to: route, fuzzy: route !== '/', includeSearch: false}) !== false,
  );

  return (
    <SidebarMenuItem>
      <SidebarMenuButton
        isActive={isActive}
        // Taller for fingers. The current section's text and icon stand out from the others'
        className="h-9 font-semibold text-muted-foreground pointer-coarse:h-11 hover:text-foreground data-active:bg-selected data-active:font-semibold data-active:text-foreground data-active:hover:bg-selected [&_svg]:text-subtle-foreground data-active:[&_svg]:text-muted-foreground"
        render={
          <Link
            to={to}
            // Else Home's link says it's the current page on every page
            activeOptions={{exact: to === '/'}}
            aria-current={isActive ? 'page' : undefined}
          />
        }
      >
        <Icon />
        <span className="min-w-0 flex-1 truncate">{label}</span>
        {count > 0 && (
          <>
            <Badge variant="highlight" size="sm" aria-hidden="true">
              {count}
            </Badge>
            <span className="sr-only">{countLabel}</span>
          </>
        )}
      </SidebarMenuButton>
    </SidebarMenuItem>
  );
}

/**
 * The button that opens the User's menu, with their settings, the administration pages for the
 * Instance Administrator, and signing out.
 */
function UserMenu({user}: {user: CurrentUser}) {
  const {t} = useTranslation(['web', 'core']);
  const queryClient = useQueryClient();
  const signOut = useMutation({
    ...logoutMutation(),
    // Fails at once when the device is offline, rather than waiting for the network unseen
    networkMode: 'always',
    onSuccess: () => forgetCurrentUser(queryClient),
    // The User stays signed in, as only the server can remove the session cookie, and the menu has
    // closed, so a toast tells them
    onError: () => {
      toast.error(t($ => $.web.shell.signOutFailed));
    },
  });

  return (
    <DropdownMenu>
      <DropdownMenuTrigger render={<SidebarMenuButton size="lg" />}>
        <UserAvatar user={user} />
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="truncate font-medium">{user.username}</span>
          {user.is_instance_administrator && (
            <span className="truncate text-xs text-muted-foreground">
              {t($ => $.core.user.instanceAdministrator)}
            </span>
          )}
        </span>
        <icons.ChevronsUpDownIcon className="ml-auto" />
      </DropdownMenuTrigger>
      <DropdownMenuContent side="top">
        <DropdownMenuItem render={<Link to="/settings" />}>
          <icons.SettingsIcon />
          {t($ => $.core.settings.title)}
        </DropdownMenuItem>
        {user.is_instance_administrator && (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuGroup>
              <DropdownMenuLabel>{t($ => $.web.shell.administration)}</DropdownMenuLabel>
              <DropdownMenuItem render={<Link to="/admin/users" />}>
                <icons.UsersIcon />
                {t($ => $.web.users.title)}
              </DropdownMenuItem>
              <DropdownMenuItem render={<Link to="/admin/media" />}>
                <icons.FilmIcon />
                {t($ => $.web.mediaBrowser.title)}
              </DropdownMenuItem>
              <DropdownMenuItem render={<Link to="/admin/sources" />}>
                <icons.FolderInputIcon />
                {t($ => $.web.sources.title)}
              </DropdownMenuItem>
              <DropdownMenuItem render={<Link to="/admin/problem-reports" />}>
                <icons.FlagIcon />
                {t($ => $.web.problemReports.title)}
              </DropdownMenuItem>
              <DropdownMenuItem render={<Link to="/admin/settings" />}>
                <icons.Settings2Icon />
                {t($ => $.web.instanceSettings.title)}
              </DropdownMenuItem>
            </DropdownMenuGroup>
          </>
        )}
        <DropdownMenuSeparator />
        <DropdownMenuItem
          disabled={signOut.isPending}
          onClick={() => {
            signOut.mutate({});
          }}
        >
          <icons.LogOutIcon />
          {t($ => $.core.user.signOut)}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
