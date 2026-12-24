import type {ReactNode} from 'react';
import {Card, CardContent, CardDescription, CardHeader} from '@/components/ui/card';

/** A card of a settings page, with its title and what its settings do. */
export function SettingsSection({
  title,
  description,
  children,
}: {
  title: string;
  description: string;
  children: ReactNode;
}) {
  return (
    <section>
      <Card>
        <CardHeader>
          <h2 className="font-heading text-xl font-semibold tracking-tight">{title}</h2>
          <CardDescription className="max-w-readable leading-6">{description}</CardDescription>
        </CardHeader>
        <CardContent>{children}</CardContent>
      </Card>
    </section>
  );
}
