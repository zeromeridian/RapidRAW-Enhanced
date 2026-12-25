/**
 * The photo metadata the Metadata panel edits (Plan item 148): IPTC Core, grouped as in Lightroom Classic's IPTC view,
 * with the EXIF fields that pair with it (`Artist` the creator, `Copyright` the notice, `ImageDescription` the
 * caption). Keys are those of the photo's `exif` map; Rust `file_management::XMP_METADATA_FIELDS` keeps them in XMP
 * (keep both lists in step).
 */

export enum IptcGroup {
  Content = 'content',
  Contact = 'contact',
  Image = 'image',
  Status = 'status',
  Copyright = 'copyright',
}

/** How a field is edited: one line (the default), several lines, or the Copyright Status choice. */
export type IptcFieldInput = 'line' | 'lines' | 'copyrightStatus';

/** A field's label, under `editor.metadata.fields`. */
type IptcFieldLabel =
  | 'address'
  | 'caption'
  | 'captionWriter'
  | 'city'
  | 'comments'
  | 'copyright'
  | 'copyrightStatus'
  | 'copyrightUrl'
  | 'country'
  | 'countryCode'
  | 'creator'
  | 'creditLine'
  | 'dateCreated'
  | 'email'
  | 'genre'
  | 'headline'
  | 'instructions'
  | 'jobId'
  | 'jobTitle'
  | 'phone'
  | 'postalCode'
  | 'sceneCode'
  | 'source'
  | 'state'
  | 'subjectCode'
  | 'sublocation'
  | 'title'
  | 'usageTerms'
  | 'website';

export interface IptcField {
  /** The key in the photo's `exif` map. */
  key: string;
  label: IptcFieldLabel;
  input?: IptcFieldInput;
}

/** `xmpRights:Marked`: absent is Unknown. */
export enum CopyrightStatus {
  Unknown = '',
  Copyrighted = 'True',
  PublicDomain = 'False',
}

export const COPYRIGHT_STATUSES = [CopyrightStatus.Unknown, CopyrightStatus.Copyrighted, CopyrightStatus.PublicDomain];

/** Each status's name, for the panel's choice and the Library's Copyright Status filter. */
export const COPYRIGHT_STATUS_LABELS = {
  [CopyrightStatus.Unknown]: 'editor.metadata.copyrightStatus.unknown',
  [CopyrightStatus.Copyrighted]: 'editor.metadata.copyrightStatus.copyrighted',
  [CopyrightStatus.PublicDomain]: 'editor.metadata.copyrightStatus.publicDomain',
} as const;

/** A photo's Copyright Status: `xmpRights:Marked` as written, anything else Unknown. */
export const copyrightStatusOf = (exif: Record<string, unknown> | null | undefined) => {
  const marked = metadataFieldText(exif, 'IptcCopyrightStatus');
  return COPYRIGHT_STATUSES.find((status) => status === marked) ?? CopyrightStatus.Unknown;
};

export const IPTC_GROUPS: Array<{ group: IptcGroup; fields: Array<IptcField> }> = [
  {
    group: IptcGroup.Content,
    fields: [
      { key: 'IptcHeadline', label: 'headline' },
      { key: 'ImageDescription', label: 'caption', input: 'lines' },
      { key: 'IptcSubjectCode', label: 'subjectCode' },
      { key: 'IptcCaptionWriter', label: 'captionWriter' },
      // EXIF only (no IPTC pair), kept from the panel's earlier Author & Copyright fields.
      { key: 'UserComment', label: 'comments', input: 'lines' },
    ],
  },
  {
    group: IptcGroup.Contact,
    fields: [
      { key: 'Artist', label: 'creator' },
      { key: 'IptcJobTitle', label: 'jobTitle' },
      { key: 'IptcCreatorAddress', label: 'address', input: 'lines' },
      { key: 'IptcCreatorCity', label: 'city' },
      { key: 'IptcCreatorRegion', label: 'state' },
      { key: 'IptcCreatorPostalCode', label: 'postalCode' },
      { key: 'IptcCreatorCountry', label: 'country' },
      { key: 'IptcCreatorPhone', label: 'phone' },
      { key: 'IptcCreatorEmail', label: 'email' },
      { key: 'IptcCreatorWebsite', label: 'website' },
    ],
  },
  {
    group: IptcGroup.Image,
    fields: [
      { key: 'IptcDateCreated', label: 'dateCreated' },
      { key: 'IptcGenre', label: 'genre' },
      { key: 'IptcSceneCode', label: 'sceneCode' },
      { key: 'IptcSublocation', label: 'sublocation' },
      { key: 'IptcCity', label: 'city' },
      { key: 'IptcState', label: 'state' },
      { key: 'IptcCountry', label: 'country' },
      { key: 'IptcCountryCode', label: 'countryCode' },
    ],
  },
  {
    group: IptcGroup.Status,
    fields: [
      { key: 'IptcTitle', label: 'title' },
      { key: 'IptcJobId', label: 'jobId' },
      { key: 'IptcInstructions', label: 'instructions', input: 'lines' },
      { key: 'IptcCreditLine', label: 'creditLine' },
      { key: 'IptcSource', label: 'source' },
    ],
  },
  {
    group: IptcGroup.Copyright,
    fields: [
      { key: 'IptcCopyrightStatus', label: 'copyrightStatus', input: 'copyrightStatus' },
      { key: 'Copyright', label: 'copyright' },
      { key: 'IptcUsageTerms', label: 'usageTerms', input: 'lines' },
      { key: 'IptcCopyrightUrl', label: 'copyrightUrl' },
    ],
  },
];

export const IPTC_FIELD_KEYS = IPTC_GROUPS.flatMap(({ fields }) => fields.map(({ key }) => key));

/** A field's text as the panel shows it: without surrounding quotes, and a camera's "default" placeholder as empty. */
export const metadataFieldText = (exif: Record<string, unknown> | null | undefined, key: string) => {
  const raw = exif?.[key];
  const text = (typeof raw === 'string' ? raw : '').replace(/^"|"$/g, '').trim();
  return text.toLowerCase() === 'default' ? '' : text;
};
