/** The product's name, from brand.json at the root of the repository. */
import brand from '../../../brand.json' with { type: 'json' };

export const NAME: string = brand.name;
