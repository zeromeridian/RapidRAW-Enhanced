import { FilterCriteria, ImageFile } from '../components/ui/AppProperties';
import { createRuleMatcher, filterCriteriaToRules } from './libraryRules';

/** The criteria that filter: the metadata filter bar's picks count only while the bar is shown, and come back with it. */
export const getActiveFilterCriteria = (filterCriteria: FilterCriteria, isMetadataFilterBarOpen: boolean) =>
  isMetadataFilterBarOpen ? filterCriteria : { ...filterCriteria, metadata: undefined };

/** The listed ratings of `images` by path, the form filters and rules read them in (`imageRatings`). */
export const ratingsOf = (images: ImageFile[]) => {
  const ratings: Record<string, number> = {};
  images.forEach((image) => {
    if (image.rating !== undefined) ratings[image.path] = image.rating;
  });
  return ratings;
};

/**
 * A test of photos against the Library filter (Quick Filter and metadata bar), made once for many photos. The filter
 * is checked as rules (`libraryRules.ts`), so a smart album or filter preset made from it matches the same photos.
 */
export const createLibraryFilter = (
  filterCriteria: FilterCriteria,
  imageRatings: Record<string, number>,
): ((image: ImageFile) => boolean) => createRuleMatcher(filterCriteriaToRules(filterCriteria), { imageRatings });
