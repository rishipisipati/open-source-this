/** Page-provided bits of the app chrome (breadcrumb leaf, draft indicator). */
class Chrome {
  crumb = $state<string | null>(null);
  draft = $state<string | null>(null);
}
export const chrome = new Chrome();
